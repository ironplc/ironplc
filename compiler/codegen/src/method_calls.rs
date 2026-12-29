//! The calls of methods and functions in a lowered body, and whether each
//! call of a method passes the instance the body runs on.
//!
//! The bytecode backend compiles a method's or function's body before each
//! body that calls it (`body_order.rs`), and gives a function block a copy of each method
//! it inherits that its bodies call on the instance they run on
//! (`layout/pous.rs`, REQ-LOW-codegen-222).

use ironplc_ir::lowered::{
    Arg, Callee, Expr, ExprKind, Place, PouId, PouKind, Program, Projection, Stmt, StmtKind,
    StrExpr, StrExprKind, VarId,
};

/// A call of a method in a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MethodCall {
    /// The method called.
    pub(crate) method: PouId,
    /// Whether the call passes the instance the calling body runs on, as a
    /// call through `THIS^` or `SUPER^` does (REQ-LOW-lowering-221).
    pub(crate) on_own_instance: bool,
}

/// The calls of methods in the body of `pou`, its prologue included, each
/// once, in the order its statements first make them.
pub(crate) fn method_calls(lowering: &Program, pou: PouId) -> Vec<MethodCall> {
    user_calls(lowering, pou)
        .into_iter()
        .filter(|call| lowering.pous().method_of(call.method).is_some())
        .collect()
}

/// The functions the body of `pou` calls, its prologue included, each once,
/// in the order its statements first call them.
pub(crate) fn function_calls(lowering: &Program, pou: PouId) -> Vec<PouId> {
    let mut functions = Vec::new();
    for call in user_calls(lowering, pou) {
        let is_function = lowering
            .parts(call.method)
            .is_some_and(|parts| parts.kind == PouKind::Function);
        if is_function && !functions.contains(&call.method) {
            functions.push(call.method);
        }
    }
    functions
}

/// The calls of user POUs in the body of `pou`, its prologue included, in
/// the order its statements first make them.
fn user_calls(lowering: &Program, pou: PouId) -> Vec<MethodCall> {
    let mut called = Calls {
        instance: lowering.parts(pou).and_then(|parts| parts.instance),
        calls: Vec::new(),
    };
    for stmts in [lowering.prologue(pou), lowering.statements(pou)]
        .into_iter()
        .flatten()
    {
        called.stmts(stmts);
    }
    called.calls
}

/// The calls made by what is walked, in a body whose instance parameter is
/// `instance`.
struct Calls {
    instance: Option<VarId>,
    calls: Vec<MethodCall>,
}

impl Calls {
    /// Records the call of `pou` with `args`, whose first argument, for a
    /// method, is the receiver.
    fn call(&mut self, pou: PouId, args: &[Arg]) {
        let on_own_instance = match args.first() {
            Some(Arg::Ref(receiver)) => {
                self.instance == Some(receiver.root())
                    && matches!(receiver.path(), [Projection::Deref])
            }
            Some(Arg::Value(_) | Arg::Str(_) | Arg::Copy(_)) | None => false,
        };
        let call = MethodCall {
            method: pou,
            on_own_instance,
        };
        if !self.calls.contains(&call) {
            self.calls.push(call);
        }
        self.args(args);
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
        match callee {
            Callee::User(pou) => self.call(*pou, args),
            Callee::Intrinsic(_) => self.args(args),
        }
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
                self.call(call.pou(), call.args());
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
                self.call(call.pou(), call.args());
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
    use super::{method_calls, MethodCall};
    use crate::test_support::{lowered, pou_named};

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
    fn method_calls_when_body_calls_methods_on_instance_then_each_once_in_call_order() {
        let program = lowered(CALLS);

        let calls = method_calls(&program, pou_named(&program, "main"));

        assert_eq!(
            vec![
                MethodCall {
                    method: pou_named(&program, "Get"),
                    on_own_instance: false,
                },
                MethodCall {
                    method: pou_named(&program, "Add"),
                    on_own_instance: false,
                },
            ],
            calls
        );
    }

    #[test]
    fn method_calls_when_body_calls_no_method_then_empty() {
        let program = lowered(CALLS);

        assert!(method_calls(&program, pou_named(&program, "Add")).is_empty());
    }

    #[test]
    fn method_calls_when_method_calls_sibling_through_this_then_on_own_instance() {
        let program = lowered(
            "
FUNCTION_BLOCK B
  VAR n : DINT; other : B2; END_VAR
  METHOD Inc n := n + 1; END_METHOD
  METHOD Twice
    THIS^.Inc();
    other.Get();
  END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK B2
  METHOD Get : DINT Get := 1; END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
  VAR b : B; END_VAR
  b.Twice();
END_PROGRAM
",
        );

        let calls = method_calls(&program, pou_named(&program, "Twice"));

        assert_eq!(
            vec![
                MethodCall {
                    method: pou_named(&program, "Inc"),
                    on_own_instance: true,
                },
                MethodCall {
                    method: pou_named(&program, "Get"),
                    on_own_instance: false,
                },
            ],
            calls
        );
    }

    #[test]
    fn method_calls_when_calls_nested_in_each_statement_then_each_found() {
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

        let names: Vec<String> = method_calls(&program, pou_named(&program, "main"))
            .iter()
            .map(|call| program.pous().name(call.method).unwrap().to_string())
            .collect();
        assert_eq!(vec!["M1", "M2", "M3", "M5", "M6", "M7", "M4", "M8"], names);
    }
}
