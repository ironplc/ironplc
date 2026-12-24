//! Semantic rule that keeps a function block's `VAR_IN_OUT` bound only for
//! the invocation that binds it.
//!
//! A function block's `VAR_IN_OUT` holds a reference to the caller's
//! variable (`specs/design/var-in-out-parameters.md`, "Function blocks").
//! Two rules keep that reference from outliving the call that bound it:
//!
//! - every invocation of an instance binds every `VAR_IN_OUT` of it (P4061),
//!   so an instance never runs with a reference left over from an earlier
//!   call, and a body never sees the reference's null initial value;
//! - `fb.IO` does not name an instance's `VAR_IN_OUT` from outside the
//!   instance (P4125), which would read or write through a reference whose
//!   target the reader cannot see. Inside the block the variable is named
//!   by its own name, or through `THIS^` or `SUPER^`.
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION_BLOCK ACC
//!     VAR_IN_OUT n : INT; END_VAR
//!     n := n + 1;
//! END_FUNCTION_BLOCK
//!
//! PROGRAM main
//!     VAR a : ACC; x : INT; END_VAR
//!     a(n := x);
//! END_PROGRAM
//! ```
//!
//! ## Fails (P4061: the invocation does not bind `n`)
//!
//! ```ignore
//! PROGRAM main
//!     VAR a : ACC; END_VAR
//!     a();
//! END_PROGRAM
//! ```
//!
//! ## Fails (P4125: `a.n` from outside the instance)
//!
//! ```ignore
//! PROGRAM main
//!     VAR a : ACC; x : INT; y : INT; END_VAR
//!     a(n := x);
//!     y := a.n;
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::*,
    core::Located,
    diagnostic::{Diagnostic, Label},
    scope::ScopeNode,
    textual::*,
    type_id::TypeId,
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    semantic_type::FunctionBlockVarType,
    symbol_environment::ScopeTracker,
    variable_type,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleFunctionBlockInOut {
            context,
            diagnostics: vec![],
            scope: ScopeTracker::default(),
        },
        lib,
    )
}

struct RuleFunctionBlockInOut<'a> {
    context: &'a SemanticContext,
    diagnostics: Vec<Diagnostic>,
    /// Where the traversal is, to look variables up in the symbol
    /// environment.
    scope: ScopeTracker,
}

impl DiagnosticVisitor for RuleFunctionBlockInOut<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl RuleFunctionBlockInOut<'_> {
    /// The function block type of what `variable` names from the current
    /// scope, when it is one.
    fn block_of(&self, variable: &SymbolicVariableKind) -> Option<TypeId> {
        let types = self.context.types();
        let block = variable_type::type_id(
            variable,
            self.context.symbols(),
            types,
            &self.scope.current(),
        )?;
        types
            .get_by_id(block)
            .is_some_and(|ty| ty.representation.is_function_block())
            .then_some(block)
    }
}

impl Visitor<Infallible> for RuleFunctionBlockInOut<'_> {
    type Value = ();

    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn visit_fb_call(&mut self, node: &FbCall) -> Result<Self::Value, Infallible> {
        let block = self.block_of(&node.instance.to_variable());
        let fields = block.and_then(|block| self.context.types().instance_fields(block));
        for field in fields.unwrap_or_default() {
            if field.var_type != FunctionBlockVarType::InOut {
                continue;
            }
            let bound = node.params.iter().any(|param| match param {
                ParamAssignmentKind::NamedInput(input) => input.name == field.name,
                ParamAssignmentKind::PositionalInput(_) | ParamAssignmentKind::Output(_) => false,
            });
            if !bound {
                self.diagnostics.push(
                    Diagnostic::problem(Problem::InOutNotBound, Label::span(node.span(), "Call"))
                        .with_context("instance", &node.instance.to_string())
                        .with_context("parameter", &field.name.original().to_string()),
                );
            }
        }
        node.recurse_visit(self)
    }

    fn visit_structured_variable(
        &mut self,
        node: &StructuredVariable,
    ) -> Result<Self::Value, Infallible> {
        // Inside the block, `THIS^.IO` and `SUPER^.IO` name its own variable.
        if !matches!(node.record.as_ref(), SymbolicVariableKind::SelfRef(_)) {
            let in_out = self.block_of(&node.record).is_some_and(|block| {
                self.context
                    .types()
                    .block_field(block, &node.field)
                    .is_some_and(|field| field.var_type == FunctionBlockVarType::InOut)
            });
            if in_out {
                self.diagnostics.push(
                    Diagnostic::problem(
                        Problem::InOutAccessedOutside,
                        Label::span(node.field.span(), "VAR_IN_OUT of the instance"),
                    )
                    .with_context("variable", &node.to_string()),
                );
            }
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use crate::test_helpers::edition3_options;
    use ironplc_problems::Problem;

    const ACC: &str = "
FUNCTION_BLOCK ACC
  VAR_IN_OUT n : INT; END_VAR
  VAR_INPUT d : INT; END_VAR
  VAR_OUTPUT q : INT; END_VAR
  n := n + d;
  q := n;
END_FUNCTION_BLOCK
";

    /// [`ACC`] and a program whose variables are an instance `a` of it, an
    /// array `arr` of them, and `INT`s `x` and `y`, and whose body is `body`.
    fn program(body: &str) -> String {
        format!(
            "{ACC}
PROGRAM main
  VAR a : ACC; arr : ARRAY[1..2] OF ACC; x : INT; y : INT; END_VAR
{body}
END_PROGRAM"
        )
    }

    rule_ok!(
        apply_when_call_binds_in_out_then_ok,
        &program("a(n := x, d := 1); y := a.q;"),
        edition3_options()
    );

    rule_err!(
        apply_when_call_omits_in_out_then_p4061,
        &program("a(d := 1);"),
        [Problem::InOutNotBound],
        edition3_options()
    );

    rule_err!(
        apply_when_call_has_no_arguments_then_p4061,
        &program("a();"),
        [Problem::InOutNotBound],
        edition3_options()
    );

    rule_err!(
        apply_when_in_out_read_from_outside_then_p4125,
        &program("a(n := x); y := a.n;"),
        [Problem::InOutAccessedOutside],
        edition3_options()
    );

    rule_err!(
        apply_when_in_out_written_from_outside_then_p4125,
        &program("a(n := x); a.n := 1;"),
        [Problem::InOutAccessedOutside],
        edition3_options()
    );

    rule_err!(
        apply_when_in_out_of_array_element_named_from_outside_then_p4125,
        &program("arr[1](n := x); y := arr[1].n;"),
        [Problem::InOutAccessedOutside],
        ironplc_parser::options::CompilerOptions {
            allow_array_element_fb_call: true,
            ..edition3_options()
        }
    );

    rule_ok!(
        apply_when_block_names_own_in_out_through_this_then_ok,
        "
FUNCTION_BLOCK ACC
  VAR_IN_OUT n : INT; END_VAR
  THIS^.n := THIS^.n + 1;
END_FUNCTION_BLOCK
PROGRAM main
  VAR a : ACC; x : INT; END_VAR
  a(n := x);
END_PROGRAM",
        edition3_options()
    );

    rule_err!(
        apply_when_call_omits_inherited_in_out_then_p4061,
        "
FUNCTION_BLOCK BASE
  VAR_IN_OUT n : INT; END_VAR
  n := n + 1;
END_FUNCTION_BLOCK
FUNCTION_BLOCK DERIVED EXTENDS BASE
END_FUNCTION_BLOCK
PROGRAM main
  VAR b : DERIVED; END_VAR
  b();
END_PROGRAM",
        [Problem::InOutNotBound],
        crate::test_helpers::fb_inheritance_options()
    );
}
