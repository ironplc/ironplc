//! Semantic rule that gates a subrange spelled in place as a return type
//! (e.g. `METHOD GetN : UINT(0..10)` or `FUNCTION F : UINT(0..10)`) behind
//! `--allow-subrange-return-type`.
//!
//! IEC 61131-3 has no such form. A function returns an
//! `elementary_type_name` or a `derived_type_name` (Edition 2, B.1.5.1), and
//! a function, method or property a `Data_Type_Access` (Edition 3), which is
//! also a type name, so a subrange must be declared as a named `TYPE` to be
//! returned. Spelling it in place is an extension.
//!
//! Per ADR-0040 the grammar recognizes the superset unconditionally: the
//! return type uses the subrange rule a variable declaration uses, whose
//! tokens are all standard syntax, so there is nothing to demote. The
//! illegality is visible only in the parsed structure, which ADR-0040 rule 3
//! sends to a post-parse check, and this rule is what enforces the flag.
//!
//! A property's type is also the return type of its `GET` accessor, which
//! holds a copy of the same node. The rule reports each place the type is
//! written once, however many nodes hold it.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! FUNCTION F : UINT(0..10)
//!     F := 1;
//! END_FUNCTION
//! ```
//!
//! ## Passes
//!
//! ```ignore
//! TYPE R : UINT(0..10); END_TYPE
//! FUNCTION F : R
//!     F := 1;
//! END_FUNCTION
//! ```
use ironplc_dsl::{
    common::SubrangeReturnType,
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
    if options.allow_subrange_return_type {
        return Ok(());
    }

    run_rule(
        RuleSubrangeReturnType {
            reported: Vec::new(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleSubrangeReturnType {
    /// Where each reported type is written, so that the copy a property's
    /// `GET` accessor holds is not reported again.
    reported: Vec<SourceSpan>,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleSubrangeReturnType {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleSubrangeReturnType {
    type Value = ();

    fn visit_subrange_return_type(
        &mut self,
        node: &SubrangeReturnType,
    ) -> Result<Self::Value, Infallible> {
        let span = node.span();
        if !self.reported.contains(&span) {
            self.diagnostics.push(Diagnostic::problem(
                Problem::SubrangeReturnTypeNotAllowed,
                Label::span(span.clone(), "Subrange return type"),
            ));
            self.reported.push(span);
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_subrange_return_type: true,
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_methods_only() -> CompilerOptions {
        CompilerOptions {
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        }
    }

    const FUNCTION_SOURCE: &str = "
FUNCTION F : UINT(0..10)
F := 1;
END_FUNCTION";

    const METHOD_SOURCE: &str = "
FUNCTION_BLOCK FB_A
METHOD GetN : UINT(0..10)
GetN := 1;
END_METHOD
END_FUNCTION_BLOCK";

    const PROPERTY_SOURCE: &str = "
FUNCTION_BLOCK FB_A
VAR n : UINT(0..10); END_VAR
PROPERTY N : UINT(0..10)
GET
N := n;
END_GET
SET
n := N;
END_SET
END_PROPERTY
END_FUNCTION_BLOCK";

    rule_err!(
        apply_when_function_returns_subrange_and_flag_disabled_then_error,
        FUNCTION_SOURCE,
        [Problem::SubrangeReturnTypeNotAllowed]
    );

    rule_ok!(
        apply_when_function_returns_subrange_and_flag_enabled_then_ok,
        FUNCTION_SOURCE,
        opts_flag()
    );

    rule_err!(
        apply_when_method_returns_subrange_and_flag_disabled_then_error,
        METHOD_SOURCE,
        [Problem::SubrangeReturnTypeNotAllowed],
        opts_methods_only()
    );

    rule_ok!(
        apply_when_method_returns_subrange_and_flag_enabled_then_ok,
        METHOD_SOURCE,
        opts_flag()
    );

    // The property's type is written once, though its GET accessor holds a
    // copy of it, so it is reported once.
    rule_err!(
        apply_when_property_has_subrange_type_and_flag_disabled_then_one_error,
        PROPERTY_SOURCE,
        [Problem::SubrangeReturnTypeNotAllowed],
        opts_methods_only()
    );

    rule_ok!(
        apply_when_property_has_subrange_type_and_flag_enabled_then_ok,
        PROPERTY_SOURCE,
        opts_flag()
    );

    // A variable of a subrange spelled in place is standard syntax and is
    // never flagged, nor is a function returning a named subrange.
    rule_ok!(
        apply_when_subrange_is_variable_or_named_return_type_then_never_flagged,
        "
TYPE R : UINT(0..10); END_TYPE
FUNCTION F : R
VAR n : UINT(0..10); END_VAR
F := n;
END_FUNCTION"
    );

    rule_err_at!(
        apply_when_function_returns_subrange_then_label_is_the_type,
        FUNCTION_SOURCE,
        Problem::SubrangeReturnTypeNotAllowed,
        "UINT(0..10)"
    );
}
