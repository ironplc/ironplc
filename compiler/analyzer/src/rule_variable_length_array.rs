//! Semantic rule that gates a variable-length array (`ARRAY[*] OF INT`)
//! behind `--allow-variable-length-arrays` (P4128), and rejects one anywhere
//! but as the type of a `VAR_IN_OUT` parameter of a function, function block
//! or method (P4129).
//!
//! A variable-length array has no bounds of its own: it takes those of the
//! array a caller passes for it. So it can only be a parameter, and TwinCAT
//! and CODESYS allow it only in `VAR_IN_OUT`.
//!
//! Per ADR-0040 the grammar recognizes the superset unconditionally: every
//! array specification accepts `*` in place of its bounds, and this rule
//! checks the parsed structure. The placement is checked only with the flag
//! on: without it, the array is a problem wherever it is.
//!
//! ## Passes (with the flag)
//!
//! ```ignore
//! FUNCTION Sum : DINT
//! VAR_IN_OUT
//!     values : ARRAY[*] OF DINT;
//! END_VAR
//! END_FUNCTION
//! ```
//!
//! ## Fails (with the flag)
//!
//! ```ignore
//! PROGRAM main
//! VAR
//!     values : ARRAY[*] OF DINT;
//! END_VAR
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::*,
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
    lib: &Library,
    _context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleVariableLengthArray {
            allowed: options.allow_variable_length_arrays,
            takes_parameters: false,
            placed: false,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleVariableLengthArray {
    /// Whether `--allow-variable-length-arrays` is set.
    allowed: bool,
    /// Whether the traversal is inside a function, function block or method.
    takes_parameters: bool,
    /// Whether the array specification visited next is the type of a
    /// `VAR_IN_OUT` parameter, rather than a part of another type.
    placed: bool,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleVariableLengthArray {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl RuleVariableLengthArray {
    /// Visits a declaration with `visit`, whose `VAR_IN_OUT` variables may
    /// be variable-length arrays when `takes_parameters`.
    fn within(
        &mut self,
        takes_parameters: bool,
        visit: impl FnOnce(&mut Self) -> Result<(), Infallible>,
    ) -> Result<(), Infallible> {
        let outer = std::mem::replace(&mut self.takes_parameters, takes_parameters);
        let result = visit(self);
        self.takes_parameters = outer;
        result
    }
}

impl Visitor<Infallible> for RuleVariableLengthArray {
    type Value = ();

    fn visit_function_declaration(&mut self, node: &FunctionDeclaration) -> Result<(), Infallible> {
        self.within(true, |rule| node.recurse_visit(rule))
    }

    fn visit_function_block_declaration(
        &mut self,
        node: &FunctionBlockDeclaration,
    ) -> Result<(), Infallible> {
        self.within(true, |rule| node.recurse_visit(rule))
    }

    fn visit_method_declaration(&mut self, node: &MethodDeclaration) -> Result<(), Infallible> {
        // A property's accessor takes no parameters.
        self.within(node.accessor.is_none(), |rule| node.recurse_visit(rule))
    }

    fn visit_method_prototype(&mut self, node: &MethodPrototype) -> Result<(), Infallible> {
        self.within(true, |rule| node.recurse_visit(rule))
    }

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
        self.placed = self.takes_parameters
            && node.var_type == VariableType::InOut
            && matches!(node.initializer, InitialValueAssignmentKind::Array(_));
        let result = node.recurse_visit(self);
        self.placed = false;
        result
    }

    fn visit_array_subranges(&mut self, node: &ArraySubranges) -> Result<(), Infallible> {
        let placed = std::mem::replace(&mut self.placed, false);
        if let ArrayBounds::Variable(stars) = &node.bounds {
            let problem = if !self.allowed {
                Some(Problem::VariableLengthArrayNotAllowed)
            } else if !placed {
                Some(Problem::VariableLengthArrayPlacement)
            } else {
                None
            };
            if let Some(problem) = problem {
                self.diagnostics.push(Diagnostic::problem(
                    problem,
                    Label::span(span_of(stars), "Variable-length array"),
                ));
            }
        }
        node.recurse_visit(self)
    }
}

/// The span from the first of `stars` to the last.
fn span_of(stars: &[VariableBound]) -> SourceSpan {
    match stars {
        [] => SourceSpan::default(),
        [only] => only.span(),
        [first, .., last] => SourceSpan::join(&first.span(), &last.span()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{codes, rule_codes};
    use rstest::rstest;
    use spec_test_macro::spec_test;

    fn options(allow_variable_length_arrays: bool) -> CompilerOptions {
        CompilerOptions {
            allow_variable_length_arrays,
            allow_fb_inheritance: true,
            allow_ref_to: true,
            allow_top_level_var_global: true,
            ..CompilerOptions::default()
        }
    }

    const FUNCTION: &str =
        "FUNCTION F : DINT VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR F := 1; END_FUNCTION";

    #[spec_test(REQ_VLA_analyzer_001)]
    fn apply_when_flag_off_then_p4128() {
        assert_eq!(
            rule_codes(apply, FUNCTION, &options(false)),
            codes(&[Problem::VariableLengthArrayNotAllowed])
        );
    }

    #[test]
    fn apply_when_flag_off_and_misplaced_then_only_p4128() {
        assert_eq!(
            rule_codes(
                apply,
                "PROGRAM main VAR a : ARRAY[*] OF INT; END_VAR END_PROGRAM",
                &options(false)
            ),
            codes(&[Problem::VariableLengthArrayNotAllowed])
        );
    }

    #[test]
    fn apply_when_flag_off_and_stated_bounds_then_ok() {
        assert!(rule_codes(
            apply,
            "FUNCTION F : DINT VAR_IN_OUT a : ARRAY[1..2] OF INT; END_VAR F := 1; END_FUNCTION",
            &options(false)
        )
        .is_empty());
    }

    #[spec_test(REQ_VLA_analyzer_002)]
    #[rstest]
    #[case::function(FUNCTION)]
    #[case::two_dimensions(
        "FUNCTION F : DINT VAR_IN_OUT a : ARRAY[*, *] OF INT; END_VAR F := 1; END_FUNCTION"
    )]
    #[case::reference_elements(
        "FUNCTION F : DINT VAR_IN_OUT a : ARRAY[*] OF REF_TO INT; END_VAR F := 1; END_FUNCTION"
    )]
    #[case::function_block(
        "FUNCTION_BLOCK FB VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR END_FUNCTION_BLOCK"
    )]
    #[case::method(
        "FUNCTION_BLOCK FB METHOD M VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR END_METHOD END_FUNCTION_BLOCK"
    )]
    #[case::interface_method(
        "INTERFACE I METHOD M VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR END_METHOD END_INTERFACE"
    )]
    fn apply_when_in_out_parameter_then_ok(#[case] source: &str) {
        assert!(rule_codes(apply, source, &options(true)).is_empty());
    }

    #[spec_test(REQ_VLA_analyzer_003)]
    #[rstest]
    #[case::input("FUNCTION F : DINT VAR_INPUT a : ARRAY[*] OF INT; END_VAR F := 1; END_FUNCTION")]
    #[case::output(
        "FUNCTION F : DINT VAR_OUTPUT a : ARRAY[*] OF INT; END_VAR F := 1; END_FUNCTION"
    )]
    #[case::local("FUNCTION F : DINT VAR a : ARRAY[*] OF INT; END_VAR F := 1; END_FUNCTION")]
    #[case::program("PROGRAM main VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR END_PROGRAM")]
    #[case::global("VAR_GLOBAL a : ARRAY[*] OF INT; END_VAR")]
    #[case::array_type("TYPE T : ARRAY[*] OF INT; END_TYPE")]
    #[case::structure_field("TYPE T : STRUCT a : ARRAY[*] OF INT; END_STRUCT; END_TYPE")]
    #[case::reference_target(
        "FUNCTION F : DINT VAR_INPUT a : REF_TO ARRAY[*] OF INT; END_VAR F := 1; END_FUNCTION"
    )]
    #[case::after_a_parameter(
        "FUNCTION F : DINT VAR_IN_OUT b : INT; END_VAR VAR a : ARRAY[*] OF INT; END_VAR F := 1; END_FUNCTION"
    )]
    fn apply_when_not_in_out_parameter_then_p4129(#[case] source: &str) {
        assert_eq!(
            rule_codes(apply, source, &options(true)),
            codes(&[Problem::VariableLengthArrayPlacement])
        );
    }
}
