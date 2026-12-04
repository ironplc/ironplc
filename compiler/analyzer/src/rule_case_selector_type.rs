//! Semantic rule that a `CASE` selector is an integer or an enumeration.
//!
//! IEC 61131-3 defines the `CASE` statement over an expression that "shall
//! evaluate to a variable of type `ANY_INT` or enumerated data type" (see
//! 3.3.2.3). The labels are integer literals, integer ranges and enumerated
//! values, and the parser already limits them to those. This rule holds the
//! selector to the same set: a signed or unsigned integer, a subrange (which
//! narrows an integer type), or an enumeration.
//!
//! Every other type is reported, whether or not the backend could compare
//! it. A `REAL` has no integer labels to select between. A bit string
//! (`BYTE`, `WORD`, `DWORD`, `LWORD`) is a pattern rather than a magnitude,
//! and the standard does not list it; a program that selects on one compiled
//! before this rule existed, but should not have. The bit-string *label*
//! extension (`--allow-radix-case-labels`) is unaffected: it pairs a
//! radix-prefixed label with an integer selector.
//!
//! An untyped literal has no type of its own until the place it is used
//! gives it one (ADR-0028). An untyped integer literal, `CASE 1 OF`, is
//! `ANY_INT`, which a `CASE` selects on, and is accepted. An untyped real
//! literal, `CASE 1.5 OF`, is `ANY_REAL`, a real whatever it spells, and is
//! reported: a `CASE` has no real type to give it, and no integer label can
//! be compared with it.
//!
//! A selector whose type the analyzer did not resolve is skipped rather
//! than reported.
//!
//! ## Passes
//!
//! ```ignore
//! TYPE
//!     Mode : (Idle, Fill, Drain);
//!     Pct : INT (0..100);
//! END_TYPE
//! PROGRAM main
//! VAR
//!     step : DINT;
//!     mode : Mode;
//!     level : Pct;
//!     alarm : BOOL;
//! END_VAR
//!     CASE step OF
//!         1: alarm := TRUE;
//!     END_CASE;
//!     CASE mode OF
//!         Fill: alarm := FALSE;
//!     END_CASE;
//!     CASE level OF
//!         90..100: alarm := TRUE;
//!     END_CASE;
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//! VAR
//!     level : REAL;
//!     flags : WORD;
//!     alarm : BOOL;
//! END_VAR
//!     CASE level OF          (* P4053: REAL is not an integer *)
//!         1: alarm := TRUE;
//!     END_CASE;
//!     CASE flags OF          (* P4053: WORD is a bit string *)
//!         1: alarm := TRUE;
//!     END_CASE;
//!     CASE 1.5 OF            (* P4053: a real literal is a real *)
//!         1: alarm := TRUE;
//!     END_CASE;
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::{GenericTypeName, Library},
    core::Located,
    diagnostic::{Diagnostic, Label},
    textual::{Case, Expr, ExprType},
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    semantic_type::SemanticType,
    type_environment::TypeEnvironment,
    value_type,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleCaseSelectorType {
            type_environment: context.types(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

/// Returns true if a `CASE` may select on a value of this type: `ANY_INT`,
/// a subrange of one, or an enumeration.
///
/// `rule_case_label_type` asks the same question to find the selectors
/// whose labels are integers, so that a selector this rule reports does not
/// have its labels reported as well.
pub(crate) fn is_selectable(representation: &SemanticType) -> bool {
    matches!(
        representation,
        SemanticType::Int { .. }
            | SemanticType::UInt { .. }
            | SemanticType::Subrange { .. }
            | SemanticType::Enumeration { .. }
    )
}

struct RuleCaseSelectorType<'a> {
    type_environment: &'a TypeEnvironment,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleCaseSelectorType<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl RuleCaseSelectorType<'_> {
    /// The type of `selector`, as a diagnostic shows it, when a `CASE`
    /// cannot select on it; `None` when it can or when the type is not known.
    fn unselectable_type(&self, selector: &Expr) -> Option<String> {
        if let Some(representation) = self.type_environment.representation_of_expr(selector) {
            if is_selectable(representation) {
                return None;
            }
        }
        match selector.expr_type.as_ref()? {
            ExprType::Concrete(id) | ExprType::Inferred(id) => {
                Some(value_type::describe(self.type_environment, *id))
            }
            // An untyped real literal is a real whatever type its context
            // would give it, and a `CASE` has no real type to give it; a
            // bitwise operation on literals is a bit string, which a `CASE`
            // does not select on either.
            ExprType::Literal(
                generic @ (GenericTypeName::AnyReal | GenericTypeName::UntypedBitString),
            ) => Some(generic.as_str().to_string()),
            // An untyped integer literal is `ANY_INT`, which a `CASE`
            // selects on; the other categories are not a literal's.
            ExprType::Literal(_) | ExprType::Null | ExprType::Error => None,
        }
    }
}

impl Visitor<Infallible> for RuleCaseSelectorType<'_> {
    type Value = ();

    fn visit_case(&mut self, node: &Case) -> Result<Self::Value, Infallible> {
        if let Some(actual) = self.unselectable_type(&node.selector) {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::CaseSelectorTypeInvalid,
                    Label::span(node.selector.span(), "CASE selector"),
                )
                .with_context("actual", &actual.to_string()),
            );
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::diagnostic_codes;
    use crate::test_helpers::rule_diagnostics;
    use rstest::rstest;

    /// A program whose only `CASE` selects on `sel`, declared as
    /// `declared_type`, with a plain integer label.
    fn program_selecting_on(declared_type: &str) -> String {
        format!(
            "
PROGRAM main
VAR
    sel : {declared_type};
    y : INT;
END_VAR
    CASE sel OF
        1: y := 1;
    END_CASE;
END_PROGRAM"
        )
    }

    fn diagnostics_for(program: &str) -> Vec<Diagnostic> {
        rule_diagnostics(apply, program, &CompilerOptions::default())
    }

    #[rstest]
    #[case::sint("SINT")]
    #[case::int("INT")]
    #[case::dint("DINT")]
    #[case::lint("LINT")]
    #[case::usint("USINT")]
    #[case::uint("UINT")]
    #[case::udint("UDINT")]
    #[case::ulint("ULINT")]
    fn apply_when_selector_is_integer_then_ok(#[case] declared_type: &str) {
        assert!(diagnostics_for(&program_selecting_on(declared_type)).is_empty());
    }

    #[rstest]
    #[case::real("REAL")]
    #[case::lreal("LREAL")]
    #[case::bool("BOOL")]
    #[case::byte("BYTE")]
    #[case::word("WORD")]
    #[case::dword("DWORD")]
    #[case::lword("LWORD")]
    #[case::string("STRING")]
    #[case::wstring("WSTRING")]
    #[case::time("TIME")]
    #[case::ltime("LTIME")]
    #[case::date("DATE")]
    #[case::ldate("LDATE")]
    #[case::time_of_day("TIME_OF_DAY")]
    #[case::ltime_of_day("LTIME_OF_DAY")]
    #[case::date_and_time("DATE_AND_TIME")]
    #[case::ldate_and_time("LDATE_AND_TIME")]
    fn apply_when_selector_is_not_integer_then_p4053(#[case] declared_type: &str) {
        let diagnostics = diagnostics_for(&program_selecting_on(declared_type));

        assert_eq!(
            diagnostic_codes(&diagnostics),
            [Problem::CaseSelectorTypeInvalid.code()]
        );
    }

    rule_ok!(
        apply_when_selector_is_enumeration_then_ok,
        "
TYPE
    Mode : (Idle, Fill, Drain);
END_TYPE

PROGRAM main
VAR
    mode : Mode;
    y : INT;
END_VAR
    CASE mode OF
        Fill: y := 1;
    END_CASE;
END_PROGRAM"
    );

    rule_ok!(
        apply_when_selector_is_named_subrange_then_ok,
        "
TYPE
    Pct : INT (0..100);
END_TYPE

PROGRAM main
VAR
    level : Pct;
    y : INT;
END_VAR
    CASE level OF
        90..100: y := 1;
    END_CASE;
END_PROGRAM"
    );

    rule_ok!(
        /// An alias of an integer type resolves to the integer type.
        apply_when_selector_is_alias_of_integer_then_ok,
        "
TYPE
    Counter : DINT := 0;
END_TYPE

PROGRAM main
VAR
    n : Counter;
    y : INT;
END_VAR
    CASE n OF
        1: y := 1;
    END_CASE;
END_PROGRAM"
    );

    rule_ok!(
        /// An untyped integer literal is `ANY_INT`, which a `CASE` selects
        /// on.
        apply_when_selector_is_integer_literal_then_ok,
        "
PROGRAM main
VAR
    y : INT;
END_VAR
    CASE 1 OF
        1: y := 1;
    END_CASE;
END_PROGRAM"
    );

    #[rstest]
    #[case::literal("1.5")]
    #[case::whole_valued("2.0")]
    #[case::negative("-1.5")]
    #[case::arithmetic_of_literals("1.0 + 0.5")]
    fn apply_when_selector_is_real_literal_then_p4053(#[case] selector: &str) {
        let program = format!(
            "
PROGRAM main
VAR
    y : INT;
END_VAR
    CASE {selector} OF
        1: y := 1;
    END_CASE;
END_PROGRAM"
        );
        let diagnostics = diagnostics_for(&program);

        assert_eq!(
            diagnostic_codes(&diagnostics),
            [Problem::CaseSelectorTypeInvalid.code()]
        );
        assert!(
            diagnostics[0]
                .described
                .contains(&"actual=ANY_REAL".to_owned()),
            "{:?}",
            diagnostics[0].described
        );
    }

    rule_ok!(
        /// The selector is an expression, and its type is what is judged.
        apply_when_selector_is_integer_expression_then_ok,
        "
PROGRAM main
VAR
    a : INT;
    b : INT;
    y : INT;
END_VAR
    CASE a + b OF
        1: y := 1;
    END_CASE;
END_PROGRAM"
    );

    rule_err!(
        apply_when_selector_is_alias_of_real_then_p4053,
        "
TYPE
    Level : REAL := 0.0;
END_TYPE

PROGRAM main
VAR
    level : Level;
    y : INT;
END_VAR
    CASE level OF
        1: y := 1;
    END_CASE;
END_PROGRAM",
        [Problem::CaseSelectorTypeInvalid]
    );

    rule_err!(
        apply_when_selector_is_real_expression_then_p4053,
        "
PROGRAM main
VAR
    level : REAL;
    y : INT;
END_VAR
    CASE level * 2.0 OF
        1: y := 1;
    END_CASE;
END_PROGRAM",
        [Problem::CaseSelectorTypeInvalid]
    );

    #[test]
    fn apply_when_selector_is_real_then_diagnostic_labels_selector_and_names_type() {
        let program = program_selecting_on("REAL");
        let diagnostics = diagnostics_for(&program);

        assert_eq!(diagnostics.len(), 1);
        let start = program.find("sel OF").unwrap();
        assert_eq!(diagnostics[0].primary.location.start, start);
        assert_eq!(diagnostics[0].primary.location.end, start + "sel".len());
        assert!(
            diagnostics[0].described.contains(&"actual=real".to_owned()),
            "{:?}",
            diagnostics[0].described
        );
    }
}
