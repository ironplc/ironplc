//! Semantic rule that gates an element of an array as the control variable
//! of a `FOR` loop (e.g. `FOR offset[1] := 0 TO 9 DO`) behind
//! `--allow-array-element-for-control`, and holds each subscript of such an
//! element to an integer literal.
//!
//! IEC 61131-3 counts with a plain identifier: Edition 2 has
//! `control_variable ::= identifier` and Edition 3 a `Control_Variable` that
//! is an identifier too. Counting with an element of an array is a dialect
//! extension; which dialects enable it is defined by the dialect mapping in
//! `options.rs`, not restated here.
//!
//! Per ADR-0040 the grammar recognizes the element unconditionally. Its
//! tokens are ordinary standard syntax, so there is nothing to demote, and
//! the illegality is visible only in the parsed structure: the control
//! variable has a subscript.
//!
//! With the flag on, a subscript that is not an integer literal (after
//! constant folding, so `2 - 1` is one) is reported. No toolchain documents
//! whether such a subscript is evaluated once, when the loop starts, or on
//! every iteration, and the two count different elements when the body
//! changes the subscript, so IronPLC does not pick one. TcUnit, the program
//! this extension was added for, writes only literals.
//!
//! ## Passes (with the flag)
//!
//! ```ignore
//! PROGRAM main
//!     VAR offset : ARRAY[1..2] OF DINT; n : DINT; END_VAR
//!     FOR offset[1] := 0 TO 9 DO
//!         n := n + 1;
//!     END_FOR;
//! END_PROGRAM
//! ```
//!
//! ## Fails (with the flag)
//!
//! ```ignore
//! PROGRAM main
//!     VAR offset : ARRAY[1..2] OF DINT; i : DINT := 1; n : DINT; END_VAR
//!     FOR offset[i] := 0 TO 9 DO     (* P4135: i is not a literal *)
//!         n := n + 1;
//!     END_FOR;
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::ConstantKind,
    core::Located,
    diagnostic::{Diagnostic, Label},
    textual::{Expr, ExprKind, For, SymbolicVariableKind},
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
    run_rule(
        RuleForControlAllowed {
            allowed: options.allow_array_element_for_control,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleForControlAllowed {
    allowed: bool,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleForControlAllowed {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

/// Whether `expr` is an integer literal, in parentheses or not.
fn is_integer_literal(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Expression(inner) => is_integer_literal(inner),
        ExprKind::Const(ConstantKind::IntegerLiteral(_)) => true,
        _ => false,
    }
}

impl Visitor<Infallible> for RuleForControlAllowed {
    type Value = ();

    fn visit_for(&mut self, node: &For) -> Result<Self::Value, Infallible> {
        if let SymbolicVariableKind::Array(element) = &node.control {
            if !self.allowed {
                self.diagnostics.push(
                    Diagnostic::problem(
                        Problem::ArrayElementForControlNotAllowed,
                        Label::span(node.control.span(), "FOR control variable"),
                    )
                    .with_context("variable", &node.control.to_string()),
                );
            } else {
                for subscript in element.subscripts.iter().filter(|s| !is_integer_literal(s)) {
                    self.diagnostics.push(
                        Diagnostic::problem(
                            Problem::ForControlSubscriptNotLiteral,
                            Label::span(subscript.span(), "Subscript"),
                        )
                        .with_context("variable", &node.control.to_string()),
                    );
                }
            }
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_array_element_for_control: true,
            ..CompilerOptions::default()
        }
    }

    fn program(control: &str) -> String {
        format!(
            "
PROGRAM main
VAR
o : ARRAY[1..3] OF DINT;
m : ARRAY[1..2, 1..2] OF DINT;
i : DINT := 1;
n : DINT;
END_VAR
FOR {control} := 0 TO 3 DO
n := n + 1;
END_FOR;
END_PROGRAM"
        )
    }

    /// The problem codes `apply` reports for `source` under `options`, and
    /// the text the first one's label covers.
    fn reported(source: &str, options: &CompilerOptions) -> (Vec<String>, String) {
        let diagnostics = crate::test_helpers::rule_diagnostics(apply, source, options);
        let location = &diagnostics[0].primary.location;
        (
            crate::test_helpers::diagnostic_codes(&diagnostics)
                .into_iter()
                .map(str::to_owned)
                .collect(),
            source[location.start..location.end].to_owned(),
        )
    }

    #[test]
    fn apply_when_array_element_control_and_flag_disabled_then_error_at_variable() {
        let (codes, at) = reported(&program("o[1]"), &CompilerOptions::default());
        assert_eq!(codes, [Problem::ArrayElementForControlNotAllowed.code()]);
        assert_eq!(at, "o");
    }

    rule_ok!(
        apply_when_array_element_control_and_flag_enabled_then_ok,
        &program("o[1]"),
        opts_flag()
    );

    rule_ok!(
        apply_when_two_dimensional_element_with_literals_and_flag_enabled_then_ok,
        &program("m[1, 2]"),
        opts_flag()
    );

    // Constant folding has made `2 - 1` the literal `1` by the time the
    // rule runs.
    rule_ok!(
        apply_when_subscript_folds_to_literal_and_flag_enabled_then_ok,
        &program("o[2 - 1]"),
        opts_flag()
    );

    rule_ok!(
        apply_when_plain_control_variable_then_never_flagged,
        &program("n")
    );

    #[test]
    fn apply_when_subscript_is_variable_and_flag_enabled_then_error_at_subscript() {
        let (codes, at) = reported(&program("o[i + 1]"), &opts_flag());
        assert_eq!(codes, [Problem::ForControlSubscriptNotLiteral.code()]);
        assert_eq!(at, "i + 1");
    }

    // Only the subscript that is not a literal is reported.
    #[test]
    fn apply_when_one_of_two_subscripts_is_variable_then_one_error() {
        let (codes, _) = reported(&program("m[1, i]"), &opts_flag());
        assert_eq!(codes, [Problem::ForControlSubscriptNotLiteral.code()]);
    }

    // Without the flag the element itself is the problem; its subscripts
    // are not judged as well.
    #[test]
    fn apply_when_subscript_is_variable_and_flag_disabled_then_only_flag_error() {
        let (codes, _) = reported(&program("o[i]"), &CompilerOptions::default());
        assert_eq!(codes, [Problem::ArrayElementForControlNotAllowed.code()]);
    }
}
