//! Transformation rule that writes a call of the enclosing function block's
//! own method by its bare name as the call through `THIS^` it is.
//!
//! Inside a function block, its body and its methods may call a method the
//! block declares or inherits by its name alone: `Check(a, b);` as a
//! statement, `r := Sq(x);` in an expression. This is the internal method
//! call of IEC 61131-3 Edition 3, which CODESYS and TwinCAT accept too. The
//! call runs the method on the instance the calling body runs on, as
//! `THIS^.Check(a, b)` does, so this pass writes it that way
//! (a [`InstancePath`] that is `THIS^`), and every later pass treats it as the call
//! through `THIS^` it is (REQ-CB-analyzer-069, REQ-CB-analyzer-070).
//!
//! The parser reads `Check(a, b);` as the invocation of a function block
//! instance named `Check`, and `Sq(x)` as a call of a function named `Sq`.
//! A name is the block's method when, from the scope the call is in:
//!
//! 1. no variable the scope may use has the name
//!    ([`SymbolEnvironment::resolve_variable`]): a variable, such as a
//!    function block instance, hides a method of its name; and
//! 2. the block, or a block it extends, declares a method of the name. The
//!    method hides a function of its name, a standard function included,
//!    as a name declared in a scope hides one declared outside it.
//!
//! A call written with a library prefix (`Lib.Name(x)`) names a function,
//! and is left as it is. So is any call outside a function block: a
//! program's methods are reached by their bare name too, but that is not
//! supported yet, and `rule_function_call_declared` reports it.
use ironplc_dsl::core::Located;
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_dsl::fold::Fold;
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::textual::*;
use ironplc_dsl::{
    common::*,
    core::{Id, SourceSpan},
};

use crate::callee_resolution::MethodOwners;
use crate::symbol_environment::{Resolution, ScopeTracker, SymbolEnvironment};
use crate::type_environment::TypeEnvironment;

pub fn apply(
    lib: Library,
    symbols: &SymbolEnvironment,
    types: &TypeEnvironment,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut resolver = SelfMethodCalls {
        symbols,
        methods: MethodOwners::of_library(&lib, types),
        scope: ScopeTracker::default(),
    };
    let result = resolver.fold_library(lib).map_err(|e| vec![e])?;
    Ok((result, Vec::new()))
}

struct SelfMethodCalls<'a> {
    symbols: &'a SymbolEnvironment,
    methods: MethodOwners,
    scope: ScopeTracker,
}

impl SelfMethodCalls<'_> {
    /// Whether a bare call of `name` in the current scope calls a method of
    /// the enclosing function block.
    fn is_own_method(&self, name: &Id) -> bool {
        let scope = self.scope.current();
        if matches!(
            self.symbols.resolve_variable(name, &scope),
            Resolution::Variable { .. }
        ) {
            return false;
        }
        self.symbols
            .self_type(&scope, SelfRefKind::This)
            .is_some_and(|block| self.methods.declaring_block(&block, name).is_some())
    }

    /// The call through `THIS^` of the method `method`, written at
    /// `position`.
    fn through_this(
        method: Id,
        params: Vec<ParamAssignmentKind>,
        position: SourceSpan,
    ) -> MethodCall {
        MethodCall {
            receiver: InstancePath::self_ref(SelfRefVariable {
                kind: SelfRefKind::This,
                position: method.span(),
            }),
            method,
            params,
            position,
        }
    }
}

impl Fold<Diagnostic> for SelfMethodCalls<'_> {
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Diagnostic> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn fold_stmt_kind(&mut self, node: StmtKind) -> Result<StmtKind, Diagnostic> {
        match node {
            // Only a name alone can name a method.
            StmtKind::FbCall(FbCall {
                instance:
                    InstancePath {
                        head: PathHead::Named(name),
                        steps,
                    },
                params,
                position,
            }) if steps.is_empty() && self.is_own_method(&name) => {
                let call = Self::through_this(name, params, position);
                StmtKind::MethodCall(call).recurse_fold(self)
            }
            // A call statement whose name is a function's as well
            // (`xform_resolve_late_bound_expr_kind`): the method hides it.
            StmtKind::FunctionCall(stmt)
                if stmt.call.qualifier.is_none() && self.is_own_method(&stmt.call.name) =>
            {
                let call =
                    Self::through_this(stmt.call.name, stmt.call.param_assignment, stmt.position);
                StmtKind::MethodCall(call).recurse_fold(self)
            }
            node => node.recurse_fold(self),
        }
    }

    fn fold_expr(&mut self, node: Expr) -> Result<Expr, Diagnostic> {
        match node.kind {
            ExprKind::Function(function)
                if function.qualifier.is_none() && self.is_own_method(&function.name) =>
            {
                let call =
                    Self::through_this(function.name, function.param_assignment, node.span.clone());
                Expr {
                    kind: ExprKind::MethodCall(call),
                    ..node
                }
                .recurse_fold(self)
            }
            kind => Expr { kind, ..node }.recurse_fold(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::fb_inheritance_options;
    use ironplc_dsl::core::FileId;
    use spec_test_macro::spec_test;

    /// The library of `source`, analyzed with function block inheritance
    /// allowed.
    fn resolved(source: &str) -> Library {
        let options = fb_inheritance_options();
        let library = ironplc_parser::parse_program(source, &FileId::default(), &options).unwrap();
        let (library, _) = crate::stages::analyze(&[&library], &options).unwrap();
        library
    }

    /// The function block `name` of `library`.
    fn block<'l>(library: &'l Library, name: &str) -> &'l FunctionBlockDeclaration {
        library
            .elements
            .iter()
            .find_map(|element| match element {
                LibraryElementKind::FunctionBlockDeclaration(block)
                    if block.name == TypeName::from(name) =>
                {
                    Some(block)
                }
                _ => None,
            })
            .unwrap()
    }

    /// The statements of the body of the function block `name`.
    fn body<'l>(library: &'l Library, name: &str) -> &'l [StmtKind] {
        let FunctionBlockBodyKind::Statements(statements) = &block(library, name).body else {
            return &[];
        };
        &statements.body
    }

    /// Whether `call` calls `method` through `THIS^`.
    fn is_call_through_this(call: &MethodCall, method: &str) -> bool {
        call.method == Id::from(method)
            && call
                .receiver
                .as_self_ref()
                .is_some_and(|self_ref| self_ref.kind == SelfRefKind::This)
    }

    /// Whether `stmt` calls `method` through `THIS^`.
    fn calls_through_this(stmt: &StmtKind, method: &str) -> bool {
        matches!(
            stmt,
            StmtKind::MethodCall(call) if is_call_through_this(call, method)
        )
    }

    /// Whether `stmt` assigns a call of `method` through `THIS^`.
    fn assigns_call_through_this(stmt: &StmtKind, method: &str) -> bool {
        matches!(
            stmt,
            StmtKind::Assignment(Assignment {
                value: Expr {
                    kind: ExprKind::MethodCall(call),
                    ..
                },
                ..
            }) if is_call_through_this(call, method)
        )
    }

    const OWN: &str = "
FUNCTION_BLOCK FB_M
VAR r : LREAL; END_VAR
METHOD Sq : LREAL
VAR_INPUT x : LREAL; END_VAR
Sq := x * x;
END_METHOD
METHOD Check
VAR_INPUT a : LREAL; END_VAR
r := a;
END_METHOD
METHOD Run
Check(Sq(3.0));
END_METHOD
Check(1.0);
r := Sq(2.0);
END_FUNCTION_BLOCK";

    #[spec_test(REQ_CB_analyzer_069)]
    fn apply_when_statement_calls_own_method_by_bare_name_then_call_through_this() {
        let library = resolved(OWN);

        assert!(calls_through_this(&body(&library, "FB_M")[0], "Check"));
    }

    #[spec_test(REQ_CB_analyzer_069)]
    fn apply_when_expression_calls_own_method_by_bare_name_then_call_through_this() {
        let library = resolved(OWN);

        assert!(assigns_call_through_this(&body(&library, "FB_M")[1], "Sq"));
    }

    #[spec_test(REQ_CB_analyzer_069)]
    fn apply_when_method_calls_sibling_by_bare_name_then_call_through_this() {
        let library = resolved(OWN);
        let run = &block(&library, "FB_M").methods[2];

        assert!(calls_through_this(&run.body[0], "Check"));
    }

    #[spec_test(REQ_CB_analyzer_069)]
    fn apply_when_derived_block_calls_inherited_method_by_bare_name_then_call_through_this() {
        let library = resolved(
            "
FUNCTION_BLOCK FB_Base
VAR n : INT; END_VAR
METHOD Inc
n := n + 1;
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
Inc();
END_FUNCTION_BLOCK",
        );

        assert!(calls_through_this(&body(&library, "FB_Derived")[0], "Inc"));
    }

    #[spec_test(REQ_CB_analyzer_070)]
    fn apply_when_variable_has_method_name_then_instance_call() {
        let library = resolved(
            "
FUNCTION_BLOCK FB_Inner
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_M
VAR Check : FB_Inner; END_VAR
METHOD Check
END_METHOD
Check();
END_FUNCTION_BLOCK",
        );

        assert!(matches!(&body(&library, "FB_M")[0], StmtKind::FbCall(_)));
    }

    #[spec_test(REQ_CB_analyzer_070)]
    fn apply_when_function_has_method_name_then_method_call() {
        let library = resolved(
            "
FUNCTION Sq : LREAL
VAR_INPUT x : LREAL; END_VAR
Sq := 0.0;
END_FUNCTION
FUNCTION_BLOCK FB_M
VAR r : LREAL; END_VAR
METHOD Sq : LREAL
VAR_INPUT x : LREAL; END_VAR
Sq := x * x;
END_METHOD
r := Sq(2.0);
END_FUNCTION_BLOCK",
        );

        assert!(assigns_call_through_this(&body(&library, "FB_M")[0], "Sq"));
    }

    #[spec_test(REQ_CB_analyzer_070)]
    fn apply_when_statement_calls_function_with_method_name_then_method_call() {
        let library = resolved(
            "
FUNCTION Check : BOOL
VAR_INPUT x : INT; END_VAR
Check := FALSE;
END_FUNCTION
FUNCTION_BLOCK FB_M
METHOD Check : BOOL
VAR_INPUT x : INT; END_VAR
Check := TRUE;
END_METHOD
Check(1);
END_FUNCTION_BLOCK",
        );

        assert!(calls_through_this(&body(&library, "FB_M")[0], "Check"));
    }

    #[spec_test(REQ_CB_analyzer_070)]
    fn apply_when_bare_call_of_function_then_function_call() {
        let library = resolved(
            "
FUNCTION Twice : INT
VAR_INPUT x : INT; END_VAR
Twice := x * 2;
END_FUNCTION
FUNCTION_BLOCK FB_M
VAR r : INT; END_VAR
r := Twice(2);
END_FUNCTION_BLOCK",
        );

        assert!(matches!(
            &body(&library, "FB_M")[0],
            StmtKind::Assignment(Assignment {
                value: Expr {
                    kind: ExprKind::Function(_),
                    ..
                },
                ..
            })
        ));
    }
}
