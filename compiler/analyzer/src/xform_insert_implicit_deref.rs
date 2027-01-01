//! Post-resolution transform giving TwinCAT `REFERENCE TO` variables their
//! auto-dereferencing semantics.
//!
//! IEC 61131-3 `REF_TO` (and CODESYS `POINTER TO`) require an explicit `^` to
//! read or write the referenced value. The genuine IEC 61131-3:2013 / Beckhoff
//! TwinCAT `REFERENCE TO` type instead *auto-dereferences*: a bare use of the
//! variable reads through the reference, and a bare `:=` assignment writes
//! through it. This transform rewrites those bare uses into the explicit
//! dereference forms the backend already understands:
//!
//! * a bare read `y := r;` becomes `y := r^;` (wrap the read in `ExprKind::Deref`),
//! * a bare write `r := v;` becomes `r^ := v;` (set `Assignment::deref`),
//! * a method call `r.M();` becomes `r^.M();` (a dereference step on the
//!   receiver).
//!
//! It also lowers `__ISVALIDREF(r)` to `r <> NULL` when `allow_reference_to` is
//! set; with the flag off the call is left alone (and later reported as an
//! undeclared function).
//!
//! The transform keys on each declaration's `RefSyntax` tag, so only variables
//! declared `REFERENCE TO` are affected -- `REF_TO`/`POINTER TO` variables keep
//! their explicit-`^` behavior even when both features are enabled. It is scoped
//! to directly-declared `VAR ... : REFERENCE TO ...;` variables (the only site
//! that carries the `ReferenceTo` tag), leaving array elements and
//! `TYPE`-alias-declared references on explicit `^`.
//!
//! Which declaration a bare name means is the symbol environment's answer
//! ([`SymbolEnvironment::resolve_variable`]), so a variable behaves the same
//! wherever it is declared: in the body's own declaration, in a function block
//! it `EXTENDS`, in the function block of a method, or as a global, one of a
//! named global variable list included.
//!
//! Runs after the symbol environment is built, before call binding and
//! expression typing (so `__ISVALIDREF` is lowered before it would be flagged
//! as an undeclared function) and before the reference semantic rules
//! (`rule_ref_to`), so arithmetic/ordering on an auto-dereferenced value is
//! checked against the dereferenced value, not the reference.
//!
//! See `specs/design/reference-to-twincat.md` (PR 2).

use ironplc_dsl::common::*;
use ironplc_dsl::core::{Id, Located};
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_dsl::fold::Fold;
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::textual::*;
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::CompilerOptions;
use std::collections::HashSet;
use std::convert::Infallible;

use crate::symbol_environment::{DeclRef, Resolution, ScopeTracker, SymbolEnvironment};

/// The TwinCAT reference-validity builtin, recognized only when
/// `allow_reference_to` is set.
const IS_VALID_REF: &str = "__ISVALIDREF";

pub fn apply(
    lib: Library,
    symbols: &SymbolEnvironment,
    options: &CompilerOptions,
) -> Result<Library, Vec<Diagnostic>> {
    let mut resolver = ImplicitDeref {
        reference_to_vars: ReferenceToVars::of_library(&lib),
        symbols,
        scope: ScopeTracker::default(),
        allow_reference_to: options.allow_reference_to,
        suppress_wrap: false,
    };
    resolver.fold_library(lib).map_err(|e| vec![e])
}

/// Collects the variables a library declares `REFERENCE TO`.
#[derive(Default)]
struct ReferenceToVars {
    declared: HashSet<DeclRef>,
    scope: ScopeTracker,
}

impl ReferenceToVars {
    fn of_library(library: &Library) -> HashSet<DeclRef> {
        let mut vars = Self::default();
        let Ok(()) = vars.walk(library);
        vars.declared
    }
}

impl Visitor<Infallible> for ReferenceToVars {
    type Value = ();

    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
        if let (VariableIdentifier::Symbol(id), InitialValueAssignmentKind::Reference(init)) =
            (&node.identifier, &node.initializer)
        {
            if init.syntax == RefSyntax::ReferenceTo {
                self.declared.insert(DeclRef {
                    scope: self.scope.current(),
                    name: id.clone(),
                });
            }
        }
        Ok(())
    }
}

struct ImplicitDeref<'a> {
    /// The variables declared `REFERENCE TO`, each by the scope that declares
    /// it.
    reference_to_vars: HashSet<DeclRef>,
    symbols: &'a SymbolEnvironment,
    scope: ScopeTracker,
    allow_reference_to: bool,
    /// When set, the next folded `ExprKind::Variable` is left un-wrapped -- used
    /// so an explicit `r^` is not turned into `r^^`.
    suppress_wrap: bool,
}

impl ImplicitDeref<'_> {
    /// True if `name`, used in the current scope, is a variable declared
    /// `REFERENCE TO`.
    fn is_auto_deref_name(&self, name: &Id) -> bool {
        let resolution = self.symbols.resolve_variable(name, &self.scope.current());
        self.is_auto_deref(name, resolution)
    }

    /// True if the variable of a named global variable list is declared
    /// `REFERENCE TO`.
    fn is_auto_deref_in_list(&self, in_list: &ListVariable) -> bool {
        let resolution = self
            .symbols
            .resolve_list_variable(&in_list.list, &in_list.name);
        self.is_auto_deref(&in_list.name, resolution)
    }

    /// True if the declaration `name` resolves to is `REFERENCE TO`. This is
    /// the declaration the name reaches: for a `VAR_EXTERNAL`, the external
    /// itself rather than its global.
    fn is_auto_deref(&self, name: &Id, resolution: Resolution<'_>) -> bool {
        resolution.declared().is_some_and(|info| {
            self.reference_to_vars.contains(&DeclRef {
                scope: info.scope.clone(),
                name: name.clone(),
            })
        })
    }

    /// True if `var` is a variable alone, with no field or subscript, that is
    /// declared `REFERENCE TO`.
    fn is_auto_deref_var(&self, var: &Variable) -> bool {
        match var {
            Variable::Symbolic(SymbolicVariableKind::Named(named)) => {
                self.is_auto_deref_name(&named.name)
            }
            Variable::Symbolic(SymbolicVariableKind::InList(in_list)) => {
                self.is_auto_deref_in_list(in_list)
            }
            _ => false,
        }
    }

    /// If `func` is a recognized `__ISVALIDREF(r)` call (and the feature is
    /// enabled), returns its single argument expression.
    fn isvalidref_arg(&self, func: &Function) -> Option<Expr> {
        if !self.allow_reference_to {
            return None;
        }
        if !func.name.to_string().eq_ignore_ascii_case(IS_VALID_REF) {
            return None;
        }
        match func.param_assignment.as_slice() {
            [arg] => arg.input_expr().cloned(),
            _ => None,
        }
    }
}

impl Fold<Diagnostic> for ImplicitDeref<'_> {
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Diagnostic> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn fold_assignment(&mut self, node: Assignment) -> Result<Assignment, Diagnostic> {
        // A bare `:=` write to a REFERENCE TO variable stores *through* the
        // reference. Skip `REF=` bindings (which rebind the reference itself)
        // and skip when the value is itself a reference-binding form (`REF(x)`
        // or `NULL`), which set/clear the reference rather than write through
        // it. Determined on the original value kind (folding never changes a
        // `Ref`/`Null` into something else).
        let target_is_auto_deref = self.is_auto_deref_var(&node.target);
        let value_binds = matches!(&node.value.kind, ExprKind::Ref(_) | ExprKind::Null(_));

        let mut folded = node.recurse_fold(self)?;

        if target_is_auto_deref && !folded.ref_bind && !value_binds {
            folded.deref = true;
        }
        Ok(folded)
    }

    /// A method call on a REFERENCE TO variable, `r.M()`, calls the method on
    /// the instance the variable refers to, so its receiver is `r^`. An
    /// explicit `r^` is left as written.
    fn fold_method_call(&mut self, node: MethodCall) -> Result<MethodCall, Diagnostic> {
        let mut folded = node.recurse_fold(self)?;
        let receiver = &mut folded.receiver;
        let is_auto_deref = match &receiver.head {
            PathHead::Named(name) => self.is_auto_deref_name(name),
            PathHead::InList(in_list) => self.is_auto_deref_in_list(in_list),
            PathHead::SelfRef(_) => false,
        };
        let explicit = matches!(receiver.steps.first(), Some(PathStep::Deref));
        if is_auto_deref && !explicit {
            receiver.steps.insert(0, PathStep::Deref);
        }
        Ok(folded)
    }

    fn fold_expr_kind(&mut self, node: ExprKind) -> Result<ExprKind, Diagnostic> {
        match node {
            // Lower `__ISVALIDREF(r)` to `r <> NULL` -- a comparison of the
            // reference *value* (not its dereference) against the null
            // sentinel. The argument is used verbatim so it is not wrapped.
            ExprKind::Function(func) => {
                if let Some(arg) = self.isvalidref_arg(&func) {
                    let span = arg.span();
                    return Ok(ExprKind::Compare(Box::new(CompareExpr {
                        op: CompareOp::Ne,
                        left: arg,
                        right: Expr::new(ExprKind::Null(span)),
                    })));
                }
                Ok(ExprKind::Function(func.recurse_fold(self)?))
            }
            // An explicit `r^`: fold the inner variable's own children but do
            // not auto-wrap the variable itself (that would produce `r^^`).
            ExprKind::Deref(inner) => {
                if matches!(inner.kind, ExprKind::Variable(_)) {
                    self.suppress_wrap = true;
                    let folded = self.fold_expr(*inner)?;
                    self.suppress_wrap = false;
                    Ok(ExprKind::Deref(Box::new(folded)))
                } else {
                    Ok(ExprKind::Deref(Box::new(self.fold_expr(*inner)?)))
                }
            }
            // A bare read of a REFERENCE TO variable reads *through* it.
            ExprKind::Variable(var) => {
                let suppress = self.suppress_wrap;
                self.suppress_wrap = false;
                let folded = var.recurse_fold(self)?;
                if !suppress && self.is_auto_deref_var(&folded) {
                    Ok(ExprKind::Deref(Box::new(Expr::new(ExprKind::Variable(
                        folded,
                    )))))
                } else {
                    Ok(ExprKind::Variable(folded))
                }
            }
            other => other.recurse_fold(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn options() -> CompilerOptions {
        CompilerOptions {
            allow_reference_to: true,
            allow_fb_inheritance: true,
            allow_top_level_var_global: true,
            ..CompilerOptions::default()
        }
    }

    /// Whether the value of the first assignment of `source` is read through
    /// a reference, after this pass.
    fn first_value_is_deref(source: &str) -> bool {
        let options = options();
        let (library, _) =
            crate::test_helpers::parse_and_resolve_types_with_options(source, &options);

        struct First(Option<bool>);
        impl Visitor<Infallible> for First {
            type Value = ();
            fn visit_assignment(&mut self, node: &Assignment) -> Result<(), Infallible> {
                if self.0.is_none() && !node.ref_bind {
                    self.0 = Some(matches!(node.value.kind, ExprKind::Deref(_)));
                }
                Ok(())
            }
        }
        let mut first = First(None);
        let _ = first.walk(&library);
        first.0.expect("an assignment")
    }

    /// The receiver of the first method call of `source`, after this pass.
    fn first_receiver(source: &str) -> InstancePath {
        let options = options();
        let (library, _) =
            crate::test_helpers::parse_and_resolve_types_with_options(source, &options);

        struct First(Option<InstancePath>);
        impl Visitor<Infallible> for First {
            type Value = ();
            fn visit_method_call(&mut self, node: &MethodCall) -> Result<(), Infallible> {
                self.0.get_or_insert_with(|| node.receiver.clone());
                Ok(())
            }
        }
        let mut first = First(None);
        let _ = first.walk(&library);
        first.0.expect("a method call")
    }

    const MOTOR: &str = "
FUNCTION_BLOCK FB_Motor
METHOD Start
END_METHOD
END_FUNCTION_BLOCK
";

    #[test]
    fn apply_when_method_called_on_reference_to_then_receiver_is_dereferenced() {
        let source = format!(
            "{MOTOR}
PROGRAM main
VAR
    m : FB_Motor;
    rf : REFERENCE TO FB_Motor;
END_VAR
    rf REF= m;
    rf.Start();
END_PROGRAM"
        );

        assert_eq!("rf^", first_receiver(&source).to_string());
    }

    #[test]
    fn apply_when_method_called_on_instance_then_receiver_unchanged() {
        let source = format!(
            "{MOTOR}
PROGRAM main
VAR
    m : FB_Motor;
END_VAR
    m.Start();
END_PROGRAM"
        );

        assert_eq!("m", first_receiver(&source).to_string());
    }

    fn in_method(declaration: &str, locals: &str, body: &str) -> String {
        format!(
            "
FUNCTION_BLOCK FB_A
VAR
    b : INT;
    target : INT;
    {declaration}
END_VAR
METHOD M
{locals}
{body}
END_METHOD
END_FUNCTION_BLOCK"
        )
    }

    #[test]
    fn apply_when_reference_to_declared_in_method_then_bare_read_is_dereferenced() {
        let source = in_method(
            "",
            "VAR r : REFERENCE TO INT; END_VAR",
            "    r REF= target;\n    b := r;",
        );
        assert!(first_value_is_deref(&source));
    }

    #[test]
    fn apply_when_reference_to_is_method_input_then_bare_read_is_dereferenced() {
        let source = in_method("", "VAR_INPUT r : REFERENCE TO INT; END_VAR", "    b := r;");
        assert!(first_value_is_deref(&source));
    }

    #[test]
    fn apply_when_method_local_hides_function_block_reference_then_read_is_not_dereferenced() {
        let source = in_method(
            "r : REFERENCE TO INT;",
            "VAR r : INT; END_VAR",
            "    b := r;",
        );
        assert!(!first_value_is_deref(&source));
    }

    #[test]
    fn apply_when_function_block_reference_used_in_method_then_read_is_dereferenced() {
        let source = in_method("r : REFERENCE TO INT;", "", "    b := r;");
        assert!(first_value_is_deref(&source));
    }

    #[test]
    fn apply_when_method_ends_then_its_reference_is_not_in_scope_in_the_next_method() {
        let source = "
FUNCTION_BLOCK FB_A
VAR
    b : INT;
END_VAR
METHOD First
VAR r : REFERENCE TO INT; END_VAR
    ;
END_METHOD
METHOD Second
VAR r : INT; END_VAR
    b := r;
END_METHOD
END_FUNCTION_BLOCK";
        assert!(!first_value_is_deref(source));
    }

    /// A block that inherits `r` from the block its base extends, with the
    /// statements `method` in a method and `body` in its body.
    fn derived(method: &str, body: &str) -> String {
        format!(
            "
FUNCTION_BLOCK FB_Base
VAR r : REFERENCE TO INT; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_Middle EXTENDS FB_Base
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_Derived EXTENDS FB_Middle
VAR b : INT; END_VAR
METHOD M
    {method}
END_METHOD
    {body}
END_FUNCTION_BLOCK"
        )
    }

    #[rstest]
    #[case::in_body("", "    b := r;")]
    #[case::in_method("    b := r;", "")]
    fn apply_when_reference_is_inherited_then_bare_read_is_dereferenced(
        #[case] method: &str,
        #[case] body: &str,
    ) {
        assert!(first_value_is_deref(&derived(method, body)));
    }

    #[test]
    fn apply_when_method_called_on_inherited_reference_then_receiver_is_dereferenced() {
        let source = format!(
            "{MOTOR}
FUNCTION_BLOCK FB_Base
VAR rf : REFERENCE TO FB_Motor; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
    rf.Start();
END_FUNCTION_BLOCK"
        );

        assert_eq!("rf^", first_receiver(&source).to_string());
    }

    /// A program that reads `r`, a global `REFERENCE TO`, and declares
    /// `variables`.
    fn with_global(variables: &str) -> String {
        format!(
            "
VAR_GLOBAL r : REFERENCE TO INT; END_VAR
PROGRAM main
VAR
    b : INT;
    {variables}
END_VAR
    b := r;
END_PROGRAM"
        )
    }

    #[test]
    fn apply_when_reference_is_global_then_bare_read_is_dereferenced() {
        assert!(first_value_is_deref(&with_global("")));
    }

    #[test]
    fn apply_when_local_hides_global_reference_then_read_is_not_dereferenced() {
        assert!(!first_value_is_deref(&with_global("r : INT;")));
    }

    #[test]
    fn apply_when_another_block_declares_the_name_then_read_is_not_dereferenced() {
        let source = "
FUNCTION_BLOCK FB_A
VAR r : REFERENCE TO INT; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_B
VAR b : INT; r : INT; END_VAR
    b := r;
END_FUNCTION_BLOCK";
        assert!(!first_value_is_deref(source));
    }
}
