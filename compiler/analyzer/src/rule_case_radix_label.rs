//! Semantic rule that gates hex/binary/octal bit-string literals used as
//! `CASE` labels (e.g. `16#D012:`, `2#1010:`) behind
//! `--allow-radix-case-labels`.
//!
//! The IEC 61131-3 standard grammar for a case label (Annex B) is
//! `case_list_element ::= subrange | signed_integer | enumerated_value`,
//! where `signed_integer` is a *decimal* digit sequence. Radix-prefixed
//! bit-string literals (`hex_integer` / `binary_integer` / `octal_integer`)
//! are deliberately not in `case_list_element`, so accepting them as a
//! label is an extension. The parser always accepts
//! the form; this rule is what enforces the flag.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! FUNCTION_BLOCK FB_Example
//! VAR
//!     x : DINT;
//!     y : INT;
//! END_VAR
//! CASE x OF
//!     16#D012: y := 1;
//! END_CASE;
//! END_FUNCTION_BLOCK
//! ```
use ironplc_dsl::{
    core::Located,
    diagnostic::{Diagnostic, Label},
    textual::{Case, CaseSelectionKind},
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
    if options.allow_radix_case_labels {
        return Ok(());
    }

    run_rule(
        RuleCaseBitStringLabel {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleCaseBitStringLabel {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleCaseBitStringLabel {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleCaseBitStringLabel {
    type Value = ();

    fn visit_case(&mut self, node: &Case) -> Result<Self::Value, Infallible> {
        for group in &node.statement_groups {
            for selector in &group.selectors {
                if let CaseSelectionKind::BitStringLiteral(lit) = selector {
                    self.diagnostics.push(Diagnostic::problem(
                        Problem::RadixCaseLabelNotAllowed,
                        Label::span(lit.value.span(), "Bit-string literal CASE label"),
                    ));
                }
            }
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use crate::test_helpers::rule_diagnostics;

    use super::*;

    fn opts_with_flag() -> CompilerOptions {
        CompilerOptions {
            allow_radix_case_labels: true,
            ..CompilerOptions::default()
        }
    }

    rule_err_at!(
        apply_when_hex_case_label_and_flag_disabled_then_error,
        "
FUNCTION_BLOCK FB_Example
VAR
    x : DINT;
    y : INT;
END_VAR
CASE x OF
    16#D012: y := 1;
END_CASE;
END_FUNCTION_BLOCK",
        Problem::RadixCaseLabelNotAllowed,
        "16#D012"
    );

    rule_err_at!(
        /// Selecting on a bit string is another flag, which does not admit
        /// the label.
        apply_when_hex_case_label_on_bit_string_and_flag_disabled_then_error,
        "
PROGRAM main
VAR
    x : BYTE;
    y : INT;
END_VAR
CASE x OF
    16#0F: y := 1;
END_CASE;
END_PROGRAM",
        Problem::RadixCaseLabelNotAllowed,
        "16#0F",
        CompilerOptions {
            allow_bit_string_case_selector: true,
            ..CompilerOptions::default()
        }
    );

    rule_ok!(
        apply_when_hex_case_label_and_flag_enabled_then_ok,
        "
FUNCTION_BLOCK FB_Example
VAR
    x : DINT;
    y : INT;
END_VAR
CASE x OF
    16#D012: y := 1;
END_CASE;
END_FUNCTION_BLOCK",
        opts_with_flag()
    );

    #[test]
    fn apply_when_binary_and_octal_case_labels_and_flag_disabled_then_error_per_label() {
        let program = "
FUNCTION_BLOCK FB_Example
VAR
    x : DINT;
    y : INT;
END_VAR
CASE x OF
    2#1010: y := 1;
    8#17: y := 2;
END_CASE;
END_FUNCTION_BLOCK";

        let diagnostics = rule_diagnostics(apply, program, &CompilerOptions::default());
        assert_eq!(diagnostics.len(), 2);
    }

    rule_ok!(
        apply_when_plain_decimal_case_label_then_never_flagged,
        "
FUNCTION_BLOCK FB_Example
VAR
    x : INT;
    y : INT;
END_VAR
CASE x OF
    5: y := 1;
END_CASE;
END_FUNCTION_BLOCK"
    );
}
