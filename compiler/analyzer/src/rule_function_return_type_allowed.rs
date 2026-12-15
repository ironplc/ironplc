//! Semantic rule that gates a function declared without a return type
//! (`FUNCTION F` followed directly by its variables) behind
//! `--allow-function-without-return-type`.
//!
//! IEC 61131-3 Edition 2 declares every function with a return type.
//! TwinCAT and CODESYS also accept a function without one, which returns no
//! value. The parser accepts the declaration in every dialect, and per
//! ADR-0040 rule 3, this post-parse rule enforces the flag
//! (REQ-CB-analyzer-073).
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! FUNCTION F_LOG
//! VAR_INPUT s : STRING; END_VAR
//! END_FUNCTION
//! ```
use ironplc_dsl::{
    common::FunctionDeclaration,
    core::Located,
    diagnostic::{Diagnostic, Label},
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
    if options.allow_function_without_return_type {
        return Ok(());
    }

    run_rule(
        RuleFunctionReturnTypeAllowed {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleFunctionReturnTypeAllowed {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleFunctionReturnTypeAllowed {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleFunctionReturnTypeAllowed {
    type Value = ();

    fn visit_function_declaration(
        &mut self,
        node: &FunctionDeclaration,
    ) -> Result<Self::Value, Infallible> {
        if node.return_type.is_none() {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::FunctionWithoutReturnTypeNotAllowed,
                    Label::span(node.name.span(), "Function without a return type"),
                )
                .with_context_id("function", &node.name),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::rule_codes;
    use ironplc_parser::options::Dialect;
    use rstest::rstest;
    use spec_test_macro::spec_test;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_function_without_return_type: true,
            ..CompilerOptions::default()
        }
    }

    const SOURCE: &str = "
FUNCTION F_SET
VAR_INPUT
    n : INT;
END_VAR
VAR_OUTPUT
    out : INT;
END_VAR
    out := n;
END_FUNCTION";

    rule_err!(
        #[spec_test(REQ_CB_analyzer_073)]
        apply_when_function_without_return_type_and_flag_disabled_then_error,
        SOURCE,
        [Problem::FunctionWithoutReturnTypeNotAllowed]
    );

    rule_ok!(
        apply_when_function_without_return_type_and_flag_enabled_then_ok,
        SOURCE,
        opts_flag()
    );

    // A function with a return type is standard.
    rule_ok!(
        apply_when_function_with_return_type_and_flag_disabled_then_ok,
        "
FUNCTION F_T : BOOL
VAR_INPUT
    n : INT;
END_VAR
    F_T := TRUE;
END_FUNCTION"
    );

    #[spec_test(REQ_CB_analyzer_073)]
    #[rstest]
    #[case(Dialect::Codesys)]
    #[case(Dialect::TwinCat)]
    fn apply_when_dialect_sets_flag_then_function_without_return_type_ok(#[case] dialect: Dialect) {
        let codes = rule_codes(apply, SOURCE, &CompilerOptions::from_dialect(dialect));
        assert!(codes.is_empty(), "{codes:?}");
    }

    #[spec_test(REQ_CB_analyzer_073)]
    #[rstest]
    #[case(Dialect::Iec61131_3Ed2)]
    #[case(Dialect::Iec61131_3Ed3)]
    #[case(Dialect::Rusty)]
    fn apply_when_dialect_does_not_set_flag_then_error(#[case] dialect: Dialect) {
        let codes = rule_codes(apply, SOURCE, &CompilerOptions::from_dialect(dialect));
        assert_eq!(codes, [Problem::FunctionWithoutReturnTypeNotAllowed.code()]);
    }
}
