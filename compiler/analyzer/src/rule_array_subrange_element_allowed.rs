//! Semantic rule that gates an array element type spelled as a subrange
//! (e.g. `ARRAY[1..3] OF UINT(1..10)`) behind
//! `--allow-array-subrange-element`.
//!
//! IEC 61131-3 has no such form: Edition 2 declares the element type of an
//! array as a `non_generic_type_name` and Edition 3 as a `data_type_access`,
//! both of which only name a type. A subrange spelled in place is a dialect
//! extension; which dialects enable it is defined by the dialect mapping in
//! `options.rs`, not restated here. A variable declared with a subrange in
//! place (`n : UINT(0..10)`) is standard syntax and is never flagged.
//!
//! Per ADR-0040 the grammar recognizes the superset unconditionally. The
//! tokens that spell the subrange (`UINT`, `(`, `..`) are ordinary standard
//! syntax everywhere else, so there is nothing to demote, and the
//! illegality is visible only in the parsed structure: the parser records
//! the element as `ArrayElementType::Subrange`, and this rule is what
//! enforces the flag.
//!
//! The label points at the lower bound of the subrange:
//! `SubrangeSpecification` and its `ElementaryTypeName` carry no
//! `SourceSpan` of their own.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! PROGRAM main
//!     VAR a : ARRAY[1..3] OF UINT(1..10); END_VAR
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::{ArrayElementType, ArraySubranges, SignedIntegerRef},
    core::{Located, SourceSpan},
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
    if options.allow_array_subrange_element {
        return Ok(());
    }

    run_rule(
        RuleArraySubrangeElement {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleArraySubrangeElement {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleArraySubrangeElement {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

/// Where a subrange bound is written.
fn bound_span(bound: &SignedIntegerRef) -> SourceSpan {
    match bound {
        SignedIntegerRef::Literal(value) => value.value.span(),
        SignedIntegerRef::Constant(name) => name.span(),
        SignedIntegerRef::Expression(expr) => expr.span(),
        SignedIntegerRef::Typed(typed) => typed.span(),
    }
}

impl Visitor<Infallible> for RuleArraySubrangeElement {
    type Value = ();

    fn visit_array_subranges(&mut self, node: &ArraySubranges) -> Result<Self::Value, Infallible> {
        if let ArrayElementType::Subrange(spec) = &node.type_name {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::ArraySubrangeElementNotAllowed,
                    Label::span(
                        bound_span(&spec.subrange.start),
                        "Array element type spelled as a subrange",
                    ),
                )
                .with_context("base_type", &spec.type_name.to_string()),
            );
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_array_subrange_element: true,
            ..CompilerOptions::default()
        }
    }

    const SOURCE: &str = "
PROGRAM main
VAR
a : ARRAY[1..3] OF UINT(1..10);
END_VAR
END_PROGRAM";

    rule_err!(
        apply_when_array_subrange_element_and_flag_disabled_then_error,
        SOURCE,
        [Problem::ArraySubrangeElementNotAllowed]
    );

    rule_ok!(
        apply_when_array_subrange_element_and_flag_enabled_then_ok,
        SOURCE,
        opts_flag()
    );

    // The label has to point into the declaration that spells the element
    // type, or the user cannot tell which array to change.
    rule_err_at!(
        apply_when_array_subrange_element_then_label_at_lower_bound,
        "
PROGRAM main
VAR
a : ARRAY[1..3] OF INT;
b : ARRAY[1..3] OF INT(7..9);
END_VAR
END_PROGRAM",
        Problem::ArraySubrangeElementNotAllowed,
        "7"
    );

    // A subrange spelled in place for a variable is standard syntax and is
    // never flagged, whatever the flag says.
    rule_ok!(
        apply_when_variable_subrange_then_never_flagged,
        "
PROGRAM main
VAR
n : UINT(0..10);
END_VAR
END_PROGRAM"
    );

    // An element type that names a subrange type is standard syntax.
    rule_ok!(
        apply_when_array_of_named_subrange_then_never_flagged,
        "
TYPE R : UINT(1..10); END_TYPE
PROGRAM main
VAR
a : ARRAY[1..3] OF R;
END_VAR
END_PROGRAM"
    );

    // The same element type in a `TYPE` declaration and in a structure field
    // is the same extension, reported once in each place.
    rule_err!(
        apply_when_array_subrange_element_in_type_and_field_then_one_error_each,
        "
TYPE
A : ARRAY[1..3] OF UINT(1..10);
S : STRUCT f : ARRAY[1..3] OF UINT(1..10); END_STRUCT;
END_TYPE",
        [Problem::ArraySubrangeElementNotAllowed; 2]
    );
}
