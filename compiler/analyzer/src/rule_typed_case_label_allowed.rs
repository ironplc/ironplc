//! Semantic rule that gates an integer written with its type as a `CASE`
//! label or a bound of one (`INT#5:`, `WORD#16#5:`, `INT#5..INT#7:`) behind
//! `--allow-typed-case-labels`.
//!
//! IEC 61131-3:2003 (Annex B) has `case_list_element ::= subrange |
//! signed_integer | enumerated_value` and `subrange ::= signed_integer '..'
//! signed_integer`, where a `signed_integer` has no type prefix. Which
//! dialects enable the extension is defined by the dialect mapping in
//! `options.rs`, not restated here. The parser always accepts the form
//! (ADR-0040); this rule is what enforces the flag.
//!
//! Such a label is the value it states, as a plain one is: whether the
//! selector's type has that value is `rule_constant_range`'s to check
//! (`P2026`).
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! PROGRAM main
//! VAR
//!     n : INT;
//! END_VAR
//!     CASE n OF
//!         INT#5: n := 1;
//!     END_CASE;
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::{Library, TypedInteger},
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
    lib: &Library,
    _context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    if options.allow_typed_case_labels {
        return Ok(());
    }

    run_rule(
        RuleTypedCaseLabel {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleTypedCaseLabel {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleTypedCaseLabel {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleTypedCaseLabel {
    type Value = ();

    /// The parser makes one only for a `CASE` label or a bound of one.
    fn visit_typed_integer(&mut self, node: &TypedInteger) -> Result<Self::Value, Infallible> {
        self.diagnostics.push(
            Diagnostic::problem(
                Problem::TypedCaseLabelNotAllowed,
                Label::span(node.span(), "CASE label"),
            )
            .with_context("label", &node.to_string()),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_typed_case_labels: true,
            ..CompilerOptions::default()
        }
    }

    fn program(selector: &str, label: &str) -> String {
        format!(
            "
PROGRAM main
VAR
    sel : {selector};
    y : INT;
END_VAR
    CASE sel OF
        {label}: y := 1;
    END_CASE;
END_PROGRAM"
        )
    }

    rule_err_at!(
        apply_when_typed_label_and_flag_disabled_then_error,
        &program("INT", "INT#5"),
        Problem::TypedCaseLabelNotAllowed,
        "5"
    );

    rule_err!(
        apply_when_typed_bounds_and_flag_disabled_then_error_per_bound,
        &program("INT", "INT#5..INT#7"),
        [Problem::TypedCaseLabelNotAllowed; 2]
    );

    rule_err!(
        apply_when_radix_bit_string_label_and_flag_disabled_then_error,
        &program("INT", "WORD#16#5"),
        [Problem::TypedCaseLabelNotAllowed]
    );

    rule_ok!(
        apply_when_typed_label_and_flag_enabled_then_ok,
        &program("INT", "INT#5, INT#7..INT#9"),
        opts_flag()
    );

    rule_ok!(
        apply_when_plain_label_then_never_flagged,
        &program("INT", "5, 7..9")
    );
}
