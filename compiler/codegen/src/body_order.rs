//! The order the bytecode backend compiles the bodies of function blocks
//! and methods in.
//!
//! A call of a method adds the method's stack depth to its caller's, so the
//! method's body is compiled before the body that calls it
//! (`CompileContext::function_stack_depth`). A function's body is compiled
//! before every function block's and method's, since a function calls no
//! method. So each body that calls a method, a function block's or another
//! method's, comes after that method; the bodies are otherwise in the order
//! they are given. IEC 61131-3 forbids recursion, which analysis rejects
//! (P4005), so the calls between bodies form no cycle; one that slipped
//! through is reported by the call graph (`call_graph.rs`).

use std::collections::HashMap;

use ironplc_container::FunctionId;
use ironplc_ir::lowered::{
    Arg, Callee, Expr, ExprKind, Place, PouId, Program, Projection, Stmt, StmtKind, StrExpr,
    StrExprKind,
};
use ironplc_ir::Diagnostic;

use crate::compile::{CompileContext, CompiledFunction};
use crate::compile_fn::compile_user_function_block;
use crate::compile_method::compile_user_method;
use crate::layout::names::ScopeId;
use crate::layout::{BlockLayout, MethodLayout};

/// The compiled body of each user function block in `blocks`, and of each
/// of their methods, each in the order `blocks` gives them. A body is
/// compiled after each method it calls (`body_order.rs`).
pub(crate) fn compile_blocks(
    program: &Program,
    blocks: Vec<BlockLayout>,
    ctx: &mut CompileContext,
) -> Result<(Vec<CompiledFunction>, Vec<CompiledFunction>), Diagnostic> {
    /// The layout of one body, and whether it is a method's.
    enum Body {
        Block {
            function_id: FunctionId,
            scope: ScopeId,
            num_locals: u16,
        },
        Method(MethodLayout),
    }
    let mut units = Vec::new();
    for layout in blocks {
        let BlockLayout {
            function_id,
            scope,
            num_locals,
            methods,
        } = layout;
        units.push(Body::Block {
            function_id,
            scope,
            num_locals,
        });
        units.extend(methods.into_iter().map(Body::Method));
    }
    let pous: Vec<PouId> = units
        .iter()
        .map(|unit| {
            let scope = match unit {
                Body::Block { scope, .. } => *scope,
                Body::Method(layout) => layout.scope,
            };
            match scope {
                ScopeId::Pou(pou) => Ok(pou),
                ScopeId::Global => Err(Diagnostic::internal_error()),
            }
        })
        .collect::<Result<_, _>>()?;
    let order = crate::body_order::compile_order(program, &pous);
    let mut units: Vec<Option<Body>> = units.into_iter().map(Some).collect();
    let mut compiled: Vec<Option<(bool, CompiledFunction)>> = units.iter().map(|_| None).collect();
    for index in order {
        let Some(unit) = units[index].take() else {
            continue;
        };
        compiled[index] = Some(match unit {
            Body::Block {
                function_id,
                scope,
                num_locals,
            } => (
                false,
                compile_user_function_block(function_id, scope, num_locals, ctx)?,
            ),
            Body::Method(layout) => (true, compile_user_method(layout, ctx)?),
        });
    }
    let mut compiled_fb_bodies = Vec::new();
    let mut compiled_methods = Vec::new();
    for (is_method, function) in compiled.into_iter().flatten() {
        if is_method {
            compiled_methods.push(function);
        } else {
            compiled_fb_bodies.push(function);
        }
    }
    Ok((compiled_fb_bodies, compiled_methods))
}

/// The positions in `bodies` of the POUs whose bodies the backend compiles,
/// in the order it compiles them: each after every method of `bodies` it
/// calls, and otherwise in the order of `bodies`.
pub(crate) fn compile_order(lowering: &Program, bodies: &[PouId]) -> Vec<usize> {
    let position: HashMap<PouId, usize> = bodies
        .iter()
        .enumerate()
        .map(|(index, pou)| (*pou, index))
        .collect();
    let mut order = Vec::with_capacity(bodies.len());
    let mut visited = vec![false; bodies.len()];
    for start in 0..bodies.len() {
        visit(lowering, bodies, &position, start, &mut visited, &mut order);
    }
    order
}

/// Puts the body at `index` in `order` after each method of `bodies` it
/// calls, unless it is already visited.
fn visit(
    lowering: &Program,
    bodies: &[PouId],
    position: &HashMap<PouId, usize>,
    index: usize,
    visited: &mut [bool],
    order: &mut Vec<usize>,
) {
    if visited[index] {
        return;
    }
    visited[index] = true;
    for callee in methods_called(lowering, bodies[index]) {
        if let Some(callee) = position.get(&callee) {
            visit(lowering, bodies, position, *callee, visited, order);
        }
    }
    order.push(index);
}

/// The methods the body of `pou`, its prologue included, calls, in the
/// order its statements call them.
pub(crate) fn methods_called(lowering: &Program, pou: PouId) -> Vec<PouId> {
    let mut called = Calls::default();
    for stmts in [lowering.prologue(pou), lowering.statements(pou)]
        .into_iter()
        .flatten()
    {
        called.stmts(stmts);
    }
    called
        .pous
        .into_iter()
        .filter(|pou| lowering.pous().method_of(*pou).is_some())
        .collect()
}

/// The POUs called by what is walked, each once, in the order they are
/// first called.
#[derive(Default)]
struct Calls {
    pous: Vec<PouId>,
}

impl Calls {
    fn call(&mut self, pou: PouId) {
        if !self.pous.contains(&pou) {
            self.pous.push(pou);
        }
    }

    fn stmts(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            self.stmt(stmt);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt.kind() {
            StmtKind::Assign { place, value } | StmtKind::AssignBits { place, value, .. } => {
                self.place(place);
                self.expr(value);
            }
            StmtKind::AssignStr { place, value } => {
                self.place(place);
                self.str_expr(value);
            }
            StmtKind::Copy { dst, src } => {
                self.place(dst);
                self.place(src);
            }
            StmtKind::FbCall { instance, .. } => self.place(instance),
            StmtKind::Call { callee, args } => self.callee(callee, args),
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.expr(cond);
                self.stmts(then);
                self.stmts(otherwise);
            }
            StmtKind::Case {
                selector,
                arms,
                otherwise,
            } => {
                self.expr(selector);
                for arm in arms {
                    self.stmts(arm.body());
                }
                self.stmts(otherwise);
            }
            StmtKind::For {
                control,
                from,
                to,
                body,
                ..
            } => {
                self.place(control);
                self.expr(from);
                self.expr(to);
                self.stmts(body);
            }
            StmtKind::Loop {
                body, continuing, ..
            } => {
                self.stmts(body);
                self.stmts(continuing);
            }
            StmtKind::Exit(_) | StmtKind::Continue(_) | StmtKind::Return => {}
        }
    }

    fn callee(&mut self, callee: &Callee, args: &[Arg]) {
        if let Callee::User(pou) = callee {
            self.call(*pou);
        }
        self.args(args);
    }

    fn args(&mut self, args: &[Arg]) {
        for arg in args {
            match arg {
                Arg::Value(expr) => self.expr(expr),
                Arg::Str(expr) => self.str_expr(expr),
                Arg::Ref(place) | Arg::Copy(place) => self.place(place),
            }
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match expr.kind() {
            ExprKind::Const(_) | ExprKind::Null => {}
            ExprKind::Read(place) | ExprKind::RefTo(place) => self.place(place),
            ExprKind::Convert(value)
            | ExprKind::ConvertChecked(value)
            | ExprKind::Truncate { value, .. }
            | ExprKind::Unary { value, .. } => self.expr(value),
            ExprKind::Binary { lhs, rhs, .. }
            | ExprKind::Compare { lhs, rhs, .. }
            | ExprKind::ShortCircuit { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Call { callee, args } => self.callee(callee, args),
            ExprKind::InPlaceCall(call) => {
                self.call(call.pou());
                self.args(call.args());
                self.stmts(call.stores());
            }
            ExprKind::Store { place, value } => {
                self.place(place);
                self.expr(value);
            }
        }
    }

    fn str_expr(&mut self, expr: &StrExpr) {
        match expr.kind() {
            StrExprKind::Literal(_) => {}
            StrExprKind::Read(place) => self.place(place),
            StrExprKind::Call { args, .. } => self.args(args),
            StrExprKind::InPlaceCall { call, .. } => {
                self.call(call.pou());
                self.args(call.args());
                self.stmts(call.stores());
            }
        }
    }

    /// The calls in the subscripts of `place`.
    fn place(&mut self, place: &Place) {
        for projection in place.path() {
            if let Projection::Index(index) = projection {
                for subscript in index.subscripts() {
                    self.expr(subscript);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ironplc_analyzer::CleanAnalysis;
    use ironplc_ir::lowered::{PouId, Program};

    use super::{compile_order, methods_called};

    /// The lowered program of `source`, with fully enabled function block
    /// inheritance.
    fn lowered(source: &str) -> Program {
        let options = ironplc_parser::options::CompilerOptions {
            allow_fb_inheritance: true,
            ..Default::default()
        };
        let library =
            ironplc_parser::parse_program(source, &ironplc_ir::FileId::default(), &options)
                .unwrap();
        let (library, context) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
        let analysis = CleanAnalysis::new(&library, &context).unwrap();
        ironplc_lowering::lower(&analysis).unwrap()
    }

    /// The POU named `name`.
    fn pou(program: &Program, name: &str) -> PouId {
        program
            .pous()
            .ids()
            .find(|pou| {
                program
                    .pous()
                    .name(*pou)
                    .is_some_and(|n| n.to_string().eq_ignore_ascii_case(name))
            })
            .unwrap()
    }

    const CALLS: &str = "
FUNCTION_BLOCK Counter
  VAR n : DINT; END_VAR
  METHOD Add
    VAR_INPUT k : DINT; END_VAR
    n := n + k;
  END_METHOD
  METHOD Get : DINT
    Get := n;
  END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
  VAR c : Counter; values : ARRAY[0..3] OF DINT; r : DINT; END_VAR
  IF r > 0 THEN
    values[c.Get()] := 1;
  END_IF;
  c.Add(k := 2);
  c.Add(k := 3);
END_PROGRAM
";

    #[test]
    fn methods_called_when_body_calls_methods_then_each_once_in_call_order() {
        let program = lowered(CALLS);

        let called = methods_called(&program, pou(&program, "main"));

        assert_eq!(vec![pou(&program, "Get"), pou(&program, "Add")], called);
    }

    #[test]
    fn methods_called_when_calls_nested_in_each_statement_then_each_found() {
        let program = lowered(
            "
FUNCTION_BLOCK B
  METHOD M1 : DINT M1 := 1; END_METHOD
  METHOD M2 : DINT M2 := 2; END_METHOD
  METHOD M3 : DINT M3 := 3; END_METHOD
  METHOD M4 : DINT M4 := 4; END_METHOD
  METHOD M5 : BOOL M5 := TRUE; END_METHOD
  METHOD M6 : DINT VAR_OUTPUT q : DINT; END_VAR q := 1; M6 := 6; END_METHOD
  METHOD M7 : BOOL M7 := FALSE; END_METHOD
  METHOD M8 : DINT M8 := 8; END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
  VAR b : B; i : DINT; w : WORD; s : STRING; q : DINT; x : BOOL; END_VAR
  FOR i := b.M1() TO b.M2() DO
    CASE b.M3() OF
      1: w.0 := b.M5();
    ELSE
      i := b.M6(q => q);
    END_CASE;
  END_FOR;
  WHILE b.M7() DO
    x := NOT x;
  END_WHILE;
  s := INT_TO_STRING(DINT_TO_INT(b.M4()));
  IF x THEN
    i := b.M8();
  END_IF;
END_PROGRAM
",
        );

        let called = methods_called(&program, pou(&program, "main"));

        let names: Vec<String> = called
            .iter()
            .map(|method| program.pous().name(*method).unwrap().to_string())
            .collect();
        assert_eq!(vec!["M1", "M2", "M3", "M5", "M6", "M7", "M4", "M8"], names);
    }

    #[test]
    fn methods_called_when_body_calls_no_method_then_empty() {
        let program = lowered(CALLS);

        assert!(methods_called(&program, pou(&program, "Add")).is_empty());
    }

    #[test]
    fn compile_order_when_body_calls_later_method_then_method_first() {
        let program = lowered(CALLS);
        let bodies = [
            pou(&program, "main"),
            pou(&program, "Counter"),
            pou(&program, "Add"),
            pou(&program, "Get"),
        ];

        assert_eq!(vec![3, 2, 0, 1], compile_order(&program, &bodies));
    }

    #[test]
    fn compile_order_when_no_body_calls_another_then_given_order() {
        let program = lowered(CALLS);
        let bodies = [
            pou(&program, "Counter"),
            pou(&program, "Add"),
            pou(&program, "Get"),
        ];

        assert_eq!(vec![0, 1, 2], compile_order(&program, &bodies));
    }
}
