//! Semantic rule that a `CASE` selector is an integer, an enumeration or,
//! with `--allow-bit-string-case-selector`, a bit string.
//!
//! IEC 61131-3 defines the `CASE` statement over an expression that "shall
//! evaluate to a variable of type `ANY_INT` or enumerated data type" (see
//! 3.3.2.3). The labels are integer literals, integer ranges and enumerated
//! values, and the parser already limits them to those. This rule holds the
//! selector to the same set: a signed or unsigned integer, a subrange (which
//! narrows an integer type), or an enumeration.
//!
//! A bit string (`BYTE`, `WORD`, `DWORD`, `LWORD`) is a pattern rather than a
//! magnitude, and the standard does not list it. CODESYS and TwinCAT count
//! the four among their integer types, so a bit string is accepted with
//! `--allow-bit-string-case-selector`, as the unsigned integer of its width,
//! and reported as P4133, which names the flag, without it (ADR-0084). The
//! radix-prefixed *label* is an extension of its own
//! (`--allow-radix-case-labels`), whatever the selector is.
//!
//! Every other type is reported as P4053 in every dialect, whether or not the
//! backend could compare it. A `REAL` has no integer labels to select
//! between, and a `BOOL` is not a number.
//!
//! An untyped literal has no type of its own until the place it is used
//! gives it one (ADR-0028). An untyped integer literal, `CASE 1 OF`, is
//! `ANY_INT`, which a `CASE` selects on, and is accepted. An untyped real
//! literal, `CASE 1.5 OF`, is `ANY_REAL`, a real whatever it spells, and is
//! reported: a `CASE` has no real type to give it, and no integer label can
//! be compared with it. A bitwise operation on untyped literals,
//! `CASE 6 AND 3 OF`, is a bit string, and is treated as one.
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
//!     CASE flags OF          (* P4133 on a WORD without the flag *)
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
    options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleCaseSelectorType {
            type_environment: context.types(),
            options,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

/// Returns true if a `CASE` may select on a value of this type: `ANY_INT`,
/// a subrange of one, an enumeration, or a bit string where `options` admits
/// one.
///
/// `rule_case_label_type` asks the same question to find the selectors
/// whose labels are integers, so that a selector this rule reports does not
/// have its labels reported as well.
pub(crate) fn is_selectable(representation: &SemanticType, options: &CompilerOptions) -> bool {
    match representation {
        SemanticType::Int { .. }
        | SemanticType::UInt { .. }
        | SemanticType::Subrange { .. }
        | SemanticType::Enumeration { .. } => true,
        SemanticType::Bytes { .. } => options.allow_bit_string_case_selector,
        _ => false,
    }
}

struct RuleCaseSelectorType<'a> {
    type_environment: &'a TypeEnvironment,
    options: &'a CompilerOptions,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleCaseSelectorType<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl RuleCaseSelectorType<'_> {
    /// The problem with `selector` and its type, as a diagnostic shows it,
    /// when a `CASE` cannot select on it; `None` when it can or when the type
    /// is not known.
    fn problem_with(&self, selector: &Expr) -> Option<(Problem, String)> {
        match selector.expr_type.as_ref()? {
            ExprType::Concrete(id) | ExprType::Inferred(id) => {
                let representation = self.type_environment.representation_of_expr(selector);
                if representation.is_some_and(|ty| is_selectable(ty, self.options)) {
                    return None;
                }
                let problem = match representation {
                    Some(SemanticType::Bytes { .. }) => Problem::BitStringCaseSelectorNotAllowed,
                    _ => Problem::CaseSelectorTypeInvalid,
                };
                Some((problem, value_type::describe(self.type_environment, *id)))
            }
            // An untyped real literal is a real whatever type its context
            // would give it, and a `CASE` has no real type to give it.
            ExprType::Literal(generic @ GenericTypeName::AnyReal) => Some((
                Problem::CaseSelectorTypeInvalid,
                generic.as_str().to_string(),
            )),
            // A bitwise operation on untyped literals is a bit string.
            ExprType::Literal(generic @ GenericTypeName::UntypedBitString) => {
                (!self.options.allow_bit_string_case_selector).then(|| {
                    (
                        Problem::BitStringCaseSelectorNotAllowed,
                        generic.as_str().to_string(),
                    )
                })
            }
            // An untyped integer literal is `ANY_INT`, which a `CASE`
            // selects on; the other categories are not a literal's.
            ExprType::Literal(_) | ExprType::Null | ExprType::Error => None,
        }
    }
}

impl Visitor<Infallible> for RuleCaseSelectorType<'_> {
    type Value = ();

    fn visit_case(&mut self, node: &Case) -> Result<Self::Value, Infallible> {
        if let Some((problem, actual)) = self.problem_with(&node.selector) {
            self.diagnostics.push(
                Diagnostic::problem(problem, Label::span(node.selector.span(), "CASE selector"))
                    .with_context("actual", &actual),
            );
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{codes, diagnostic_codes, rule_codes, rule_diagnostics};
    use ironplc_parser::options::Dialect;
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

    /// No dialect selects on a type that is neither an integer, an
    /// enumeration nor a bit string.
    #[rstest]
    fn apply_when_selector_is_not_integer_in_any_dialect_then_p4053(
        #[values("REAL", "LREAL", "BOOL", "STRING", "WSTRING", "TIME", "DATE")] declared_type: &str,
        #[values(
            Dialect::Iec61131_3Ed2,
            Dialect::Iec61131_3Ed3,
            Dialect::Rusty,
            Dialect::Codesys,
            Dialect::TwinCat
        )]
        dialect: Dialect,
    ) {
        assert_eq!(
            rule_codes(
                apply,
                &program_selecting_on(declared_type),
                &CompilerOptions::from_dialect(dialect)
            ),
            codes(&[Problem::CaseSelectorTypeInvalid])
        );
    }

    fn opts_with_bit_string_selector() -> CompilerOptions {
        CompilerOptions {
            allow_bit_string_case_selector: true,
            ..CompilerOptions::default()
        }
    }

    #[rstest]
    fn apply_when_selector_is_bit_string_and_flag_disabled_then_p4133(
        #[values("BYTE", "WORD", "DWORD", "LWORD")] declared_type: &str,
        #[values(Dialect::Iec61131_3Ed2, Dialect::Iec61131_3Ed3, Dialect::Rusty)] dialect: Dialect,
    ) {
        assert_eq!(
            rule_codes(
                apply,
                &program_selecting_on(declared_type),
                &CompilerOptions::from_dialect(dialect)
            ),
            codes(&[Problem::BitStringCaseSelectorNotAllowed])
        );
    }

    #[rstest]
    fn apply_when_selector_is_bit_string_and_flag_enabled_then_ok(
        #[values("BYTE", "WORD", "DWORD", "LWORD")] declared_type: &str,
        #[values(
            opts_with_bit_string_selector(),
            CompilerOptions::from_dialect(Dialect::Codesys),
            CompilerOptions::from_dialect(Dialect::TwinCat)
        )]
        options: CompilerOptions,
    ) {
        assert_eq!(
            rule_codes(apply, &program_selecting_on(declared_type), &options),
            codes(&[])
        );
    }

    /// The flag admits a bit string and nothing else.
    #[rstest]
    #[case::bool("BOOL")]
    #[case::real("REAL")]
    #[case::string("STRING")]
    #[case::time("TIME")]
    fn apply_when_selector_is_not_bit_string_and_flag_enabled_then_p4053(
        #[case] declared_type: &str,
    ) {
        assert_eq!(
            rule_codes(
                apply,
                &program_selecting_on(declared_type),
                &opts_with_bit_string_selector()
            ),
            codes(&[Problem::CaseSelectorTypeInvalid])
        );
    }

    /// A selector is judged by its type, whatever expression has it. A
    /// bitwise operation on untyped literals is a bit string too.
    #[rstest]
    #[case::alias("flags")]
    #[case::array_element("bytes[1]")]
    #[case::bitwise("b AND 16#0F")]
    #[case::bitwise_on_literals("6 AND 3")]
    #[case::typed_literal("BYTE#2")]
    fn apply_when_selector_expression_is_bit_string_then_p4133_unless_flag(#[case] selector: &str) {
        let program = format!(
            "
TYPE
    Flags : WORD;
END_TYPE

PROGRAM main
VAR
    flags : Flags;
    bytes : ARRAY [1..2] OF BYTE;
    b : BYTE;
    y : INT;
END_VAR
    CASE {selector} OF
        1: y := 1;
    END_CASE;
END_PROGRAM"
        );

        assert_eq!(
            rule_codes(apply, &program, &CompilerOptions::default()),
            codes(&[Problem::BitStringCaseSelectorNotAllowed])
        );
        assert_eq!(
            rule_codes(apply, &program, &opts_with_bit_string_selector()),
            codes(&[])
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
