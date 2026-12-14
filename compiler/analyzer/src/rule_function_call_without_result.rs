//! Semantic rule that rejects a call, in an expression, of a function
//! declared without a return type (REQ-CB-analyzer-074).
//!
//! Such a function returns no value, so there is nothing for the
//! expression to use. It may only be called as a statement
//! (REQ-CB-analyzer-071), which this rule allows. A method without a return
//! type follows the same rule, reported as P4057 by
//! `rule_method_call_declared`.
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION F_INC
//! VAR_IN_OUT n : INT; END_VAR
//!     n := n + 1;
//! END_FUNCTION
//!
//! PROGRAM main
//! VAR x : INT; END_VAR
//!     F_INC(n := x);
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//! VAR x : INT; y : INT; END_VAR
//!     y := F_INC(n := x);
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::Library,
    core::Located,
    diagnostic::{Diagnostic, Label},
    textual::{Function, FunctionCallStatement},
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleFunctionCallWithoutResult {
            context,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleFunctionCallWithoutResult<'a> {
    context: &'a SemanticContext,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleFunctionCallWithoutResult<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleFunctionCallWithoutResult<'_> {
    type Value = ();

    fn visit_function_call_statement(
        &mut self,
        node: &FunctionCallStatement,
    ) -> Result<Self::Value, Infallible> {
        // The statement's own call discards any result; only the calls in
        // its arguments are in an expression.
        node.call.recurse_visit(self)
    }

    fn visit_function(&mut self, node: &Function) -> Result<Self::Value, Infallible> {
        let without_result = self
            .context
            .functions
            .get(&node.name)
            .is_some_and(|signature| signature.return_type.is_none());
        if without_result {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::FunctionCallWithoutReturnValue,
                    Label::span(node.name.span(), "Function invocation in an expression"),
                )
                .with_context_id("function", &node.name),
            );
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spec_test_macro::spec_test;

    fn options() -> CompilerOptions {
        CompilerOptions {
            allow_function_without_return_type: true,
            allow_function_call_statement: true,
            ..CompilerOptions::default()
        }
    }

    const F_INC: &str = "
FUNCTION F_INC
VAR_IN_OUT
    n : INT;
END_VAR
    n := n + 1;
END_FUNCTION

FUNCTION F_ID : INT
VAR_INPUT
    n : INT;
END_VAR
    F_ID := n;
END_FUNCTION
";

    fn program(body: &str) -> String {
        format!(
            "{F_INC}
PROGRAM main
VAR
    x : INT;
    y : INT;
    b : BOOL;
END_VAR
{body}
END_PROGRAM"
        )
    }

    rule_ok!(
        #[spec_test(REQ_CB_analyzer_074)]
        apply_when_function_without_result_called_as_statement_then_ok,
        &program("F_INC(n := x);"),
        options()
    );

    rule_err!(
        #[spec_test(REQ_CB_analyzer_074)]
        apply_when_function_without_result_assigned_then_error,
        &program("y := F_INC(n := x);"),
        [Problem::FunctionCallWithoutReturnValue],
        options()
    );

    rule_err!(
        #[spec_test(REQ_CB_analyzer_074)]
        apply_when_function_without_result_in_condition_then_error,
        &program("IF F_INC(n := x) = 1 THEN y := 1; END_IF;"),
        [Problem::FunctionCallWithoutReturnValue],
        options()
    );

    rule_err!(
        #[spec_test(REQ_CB_analyzer_074)]
        apply_when_function_without_result_is_argument_of_call_statement_then_error,
        &program("F_INC(n := F_INC(n := x));"),
        [Problem::FunctionCallWithoutReturnValue],
        options()
    );

    rule_ok!(
        apply_when_function_with_result_in_expression_then_ok,
        &program("y := F_ID(n := x);"),
        options()
    );
}
