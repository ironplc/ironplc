//! Semantic rule that gates a call of an element of an array of function
//! block instances (e.g. `timers[i](IN := TRUE)`) behind
//! `--allow-array-element-fb-call`.
//!
//! IEC 61131-3 has no such form: Edition 2 calls an instance by
//! `fb_name`, an identifier, and Edition 3 by `FB_Instance_Name`, a name
//! that a namespace may qualify and `^` may dereference. Neither takes a
//! subscript. Calling an element is a dialect extension; which dialects
//! enable it is defined by the dialect mapping in `options.rs`, not restated
//! here. Reading or writing a field of an element (`timers[i].Q`) is a
//! variable reference, standard syntax, and is never flagged.
//!
//! Per ADR-0040 the grammar recognizes the superset unconditionally. The
//! tokens that spell the call are ordinary standard syntax, so there is
//! nothing to demote, and the illegality is visible only in the parsed
//! structure: the call's instance follows a subscript. A call through a
//! dereference alone (`p^()`) is Edition 3's and is not flagged here.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! PROGRAM main
//!     VAR timers : ARRAY[1..2] OF TON; END_VAR
//!     timers[1](IN := TRUE, PT := T#1S);
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    core::Located,
    diagnostic::{Diagnostic, Label},
    textual::{FbCall, PathStep},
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
    if options.allow_array_element_fb_call {
        return Ok(());
    }

    run_rule(
        RuleArrayElementFbCall {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleArrayElementFbCall {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleArrayElementFbCall {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleArrayElementFbCall {
    type Value = ();

    fn visit_fb_call(&mut self, node: &FbCall) -> Result<Self::Value, Infallible> {
        // A dereference alone is Edition 3's `FB_Instance_Name '^'`, so only
        // a subscript in the path makes the call an element's.
        let calls_element = node
            .instance
            .steps
            .iter()
            .any(|step| matches!(step, PathStep::Subscript(_)));
        if calls_element {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::ArrayElementFbCallNotAllowed,
                    Label::span(node.span(), "Call of an element of an array of instances"),
                )
                .with_context("instance", &node.instance.to_string()),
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
            allow_array_element_fb_call: true,
            ..CompilerOptions::default()
        }
    }

    const SOURCE: &str = "
FUNCTION_BLOCK CNT
VAR_INPUT inc : INT; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR
a : ARRAY[1..3] OF CNT;
b : CNT;
END_VAR
b(inc := 1);
a[2](inc := 1);
END_PROGRAM";

    // The label has to point at the call of the element, not at the other
    // call, or the user cannot tell which call to change.
    rule_err_at!(
        apply_when_array_element_called_and_flag_disabled_then_error_at_element,
        SOURCE,
        Problem::ArrayElementFbCallNotAllowed,
        "a[2](inc := 1)"
    );

    rule_ok!(
        apply_when_array_element_called_and_flag_enabled_then_ok,
        SOURCE,
        opts_flag()
    );

    // Edition 3 calls an instance a reference refers to (`r^()`), so a
    // dereference alone is never flagged.
    rule_ok!(
        apply_when_called_through_dereference_then_never_flagged,
        "
FUNCTION_BLOCK CNT
VAR_INPUT inc : INT; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR
r : REF_TO CNT;
END_VAR
r^(inc := 1);
END_PROGRAM",
        crate::test_helpers::edition3_options()
    );

    // A dereference of an element is still a call that subscripts.
    rule_err_at!(
        apply_when_element_dereferenced_and_flag_disabled_then_error,
        "
FUNCTION_BLOCK CNT
END_FUNCTION_BLOCK
PROGRAM main
VAR
rs : ARRAY[1..2] OF REF_TO CNT;
END_VAR
rs[1]^();
END_PROGRAM",
        Problem::ArrayElementFbCallNotAllowed,
        "rs[1]^()",
        crate::test_helpers::edition3_options()
    );

    // Reading an output of an element is a variable reference, standard
    // syntax, and is never flagged.
    rule_ok!(
        apply_when_array_element_output_read_then_never_flagged,
        "
FUNCTION_BLOCK CNT
VAR_OUTPUT q : INT; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR
a : ARRAY[1..3] OF CNT;
x : INT;
END_VAR
x := a[2].q;
END_PROGRAM"
    );
}
