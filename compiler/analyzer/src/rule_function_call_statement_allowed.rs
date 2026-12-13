//! Semantic rule that gates a statement that calls a function, discarding
//! its result (`F_T('x');`), behind `--allow-function-call-statement`.
//!
//! IEC 61131-3 Edition 2 calls a function only in an expression; a
//! statement invokes only a function block instance. TwinCAT and CODESYS
//! also let a statement call a function. The parser reads such a statement
//! as a function block invocation, and the analyzer decides, once names
//! resolve, that it calls a function (`xform_resolve_late_bound_expr_kind`).
//! Per ADR-0040 rule 3, this post-parse rule enforces the flag.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! FUNCTION F_T : BOOL
//! VAR_INPUT s : STRING; END_VAR
//!     F_T := TRUE;
//! END_FUNCTION
//!
//! PROGRAM main
//!     F_T('x');
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    core::Located,
    diagnostic::{Diagnostic, Label},
    textual::FunctionCallStatement,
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
    lib: &ironplc_dsl::common::Library,
    _context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    if options.allow_function_call_statement {
        return Ok(());
    }

    run_rule(
        RuleFunctionCallStatementAllowed {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleFunctionCallStatementAllowed {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleFunctionCallStatementAllowed {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleFunctionCallStatementAllowed {
    type Value = ();

    fn visit_function_call_statement(
        &mut self,
        node: &FunctionCallStatement,
    ) -> Result<Self::Value, Infallible> {
        self.diagnostics.push(
            Diagnostic::problem(
                Problem::FunctionCallStatementNotAllowed,
                Label::span(node.span(), "Function call statement"),
            )
            .with_context("function", &node.call.name.to_string()),
        );
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_function_call_statement: true,
            ..CompilerOptions::default()
        }
    }

    const SOURCE: &str = "
FUNCTION F_T : BOOL
VAR_INPUT
    n : INT;
END_VAR
    F_T := TRUE;
END_FUNCTION

PROGRAM main
    F_T(1);
    F_T(n := 2);
END_PROGRAM";

    rule_err!(
        apply_when_function_call_statement_and_flag_disabled_then_error,
        SOURCE,
        [Problem::FunctionCallStatementNotAllowed; 2]
    );

    rule_ok!(
        apply_when_function_call_statement_and_flag_enabled_then_ok,
        SOURCE,
        opts_flag()
    );

    rule_err!(
        apply_when_standard_function_call_statement_and_flag_disabled_then_error,
        "
PROGRAM main
VAR
    x : INT;
END_VAR
    ABS(x);
END_PROGRAM",
        [Problem::FunctionCallStatementNotAllowed]
    );

    // A function called in an expression is standard.
    rule_ok!(
        apply_when_function_call_in_expression_and_flag_disabled_then_ok,
        "
FUNCTION F_T : BOOL
VAR_INPUT
    n : INT;
END_VAR
    F_T := TRUE;
END_FUNCTION

PROGRAM main
VAR
    b : BOOL;
END_VAR
    b := F_T(1);
END_PROGRAM"
    );
}
