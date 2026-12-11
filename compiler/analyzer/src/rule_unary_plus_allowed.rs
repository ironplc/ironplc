//! Semantic rule that gates the unary plus operator (`+x`) behind
//! `--allow-unary-plus`.
//!
//! IEC 61131-3 has two unary operators, negation and `NOT` (Annex B.3.1,
//! Table 55). A plus sign is part of a literal only when it is written
//! directly against the digits (`+0.5`, `signed_integer`); white space is not
//! allowed inside a literal (2.1.4), so `+ 0.5` is not one. TwinCAT and
//! CODESYS accept a unary plus wherever a unary minus may be written. The
//! grammar recognizes it unconditionally as `UnaryOp::Pos`; per ADR-0040
//! rule 3 this post-parse rule enforces the flag.
//!
//! The rule runs at the start of type resolution, before constant folding:
//! folding replaces `+` of a literal with the literal, in a statement and in
//! a `VAR` initializer, so a later rule would not see it.
//!
//! See REQ-ETR-analyzer-017 in `specs/design/expression-type-resolution.md`.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! FUNCTION F_C : LREAL
//! VAR_INPUT x : LREAL; END_VAR
//!     F_C := (+x) + ( +    0.5 * x);
//! END_FUNCTION
//! ```
use ironplc_dsl::{
    common::Library,
    diagnostic::{Diagnostic, Label},
    textual::{Expr, ExprKind, UnaryOp},
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
};

pub fn apply(lib: &Library, options: &CompilerOptions) -> SemanticResult {
    if options.allow_unary_plus {
        return Ok(());
    }

    run_rule(
        RuleUnaryPlusAllowed {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleUnaryPlusAllowed {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleUnaryPlusAllowed {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleUnaryPlusAllowed {
    type Value = ();

    fn visit_expr(&mut self, node: &Expr) -> Result<Self::Value, Infallible> {
        if matches!(&node.kind, ExprKind::UnaryOp(unary) if unary.op == UnaryOp::Pos) {
            self.diagnostics.push(Diagnostic::problem(
                Problem::UnaryPlusNotAllowed,
                Label::span(node.span.clone(), "Unary plus"),
            ));
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::analyze;
    use crate::test_helpers::{codes, diagnostic_codes, parse_only};
    use spec_test_macro::spec_test;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_unary_plus: true,
            allow_constant_initializer_expressions: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_no_flag() -> CompilerOptions {
        CompilerOptions {
            allow_constant_initializer_expressions: true,
            ..CompilerOptions::default()
        }
    }

    fn function(body: &str) -> String {
        format!(
            "FUNCTION F_C : LREAL
VAR_INPUT x : LREAL; END_VAR
VAR y : LREAL; END_VAR
{body}
F_C := y;
END_FUNCTION"
        )
    }

    const INITIALIZER: &str = "FUNCTION F_C : LREAL
VAR y : LREAL := + 0.5; END_VAR
F_C := y;
END_FUNCTION";

    /// The codes the rule reports for `program`, run on the parsed library,
    /// as `resolve_types` runs it, before anything is folded.
    fn rule_codes(program: &str, options: &CompilerOptions) -> Vec<String> {
        let library = parse_only(program);
        match apply(&library, options) {
            Ok(()) => vec![],
            Err(diagnostics) => diagnostic_codes(&diagnostics)
                .into_iter()
                .map(String::from)
                .collect(),
        }
    }

    #[spec_test(REQ_ETR_analyzer_017)]
    #[test]
    fn apply_when_unary_plus_and_flag_disabled_then_error_per_use() {
        assert_eq!(
            rule_codes(&function("y := (+x) + ( +    0.5 * x);"), &opts_no_flag()),
            codes(&[Problem::UnaryPlusNotAllowed, Problem::UnaryPlusNotAllowed])
        );
    }

    #[spec_test(REQ_ETR_analyzer_017)]
    #[test]
    fn apply_when_unary_plus_in_initializer_and_flag_disabled_then_error() {
        assert_eq!(
            rule_codes(INITIALIZER, &opts_no_flag()),
            codes(&[Problem::UnaryPlusNotAllowed])
        );
    }

    #[spec_test(REQ_ETR_analyzer_017)]
    #[test]
    fn apply_when_signed_literal_and_flag_disabled_then_ok() {
        assert!(rule_codes(&function("y := +0.5 * x;"), &opts_no_flag()).is_empty());
    }

    #[test]
    fn apply_when_unary_plus_and_flag_enabled_then_ok() {
        assert!(
            rule_codes(&function("y := (+x) + ( +    0.5 * x);"), &opts_flag()).is_empty()
        );
    }

    #[spec_test(REQ_ETR_analyzer_017)]
    #[test]
    fn analyze_when_unary_plus_of_literal_in_initializer_then_reported_before_folding() {
        let library = parse_only(INITIALIZER);
        // rule-test-conventions: allow(pipeline) -- constant folding replaces
        // `+ 0.5` with `0.5`, so only the pipeline shows the rule runs before it.
        let diagnostics = match analyze(&[&library], &opts_no_flag()) {
            Ok((_, context)) => context.diagnostics().to_vec(),
            Err(diagnostics) => diagnostics,
        };

        assert_eq!(
            diagnostic_codes(&diagnostics),
            codes(&[Problem::UnaryPlusNotAllowed])
        );
    }
}
