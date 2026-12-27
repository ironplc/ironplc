//! Tests for an integer written with its type as a `CASE` label and as the
//! default of a subrange: it must be a value of its own type and one the
//! selector or the subrange has.

use crate::test_helpers::{codes, rule_codes_after_conversions};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;

const OK: &[Problem] = &[];
const OVERFLOW: &[Problem] = &[Problem::ConstantOverflow];

#[rstest]
#[case::in_range("SINT", "INT#5", OK)]
#[case::above_selector("SINT", "INT#200", OVERFLOW)]
#[case::above_own_type("INT", "SINT#200", OVERFLOW)]
#[case::negative_on_unsigned("ULINT", "INT#-1", OVERFLOW)]
#[case::unsigned_above_signed("LINT", "ULINT#9223372036854775808", OVERFLOW)]
#[case::bit_string_above_own_type("INT", "BYTE#256", OVERFLOW)]
#[case::bound_above_selector("SINT", "INT#5..INT#200", OVERFLOW)]
#[case::bound_above_own_type("INT", "5..SINT#200", OVERFLOW)]
fn apply_when_case_label_typed_then_checked_against_selector_and_own_type(
    #[case] selector: &str,
    #[case] label: &str,
    #[case] expected: &[Problem],
) {
    let source = format!(
        "PROGRAM main
VAR x : {selector}; y : INT; END_VAR
CASE x OF
{label}: y := 1;
END_CASE;
END_PROGRAM"
    );
    let options = CompilerOptions::from_dialect(Dialect::Rusty);
    assert_eq!(
        rule_codes_after_conversions(super::apply, &source, &options),
        codes(expected)
    );
}

#[rstest]
#[case::in_range("DINT#3", OK)]
#[case::outside_subrange("INT#9", OVERFLOW)]
fn apply_when_subrange_default_typed_then_checked_against_subrange(
    #[case] default: &str,
    #[case] expected: &[Problem],
) {
    let options = CompilerOptions::from_dialect(Dialect::Rusty);
    for source in [
        format!("TYPE L : INT(1..5) := {default}; END_TYPE"),
        format!("PROGRAM main VAR m : INT(1..5) := {default}; END_VAR END_PROGRAM"),
    ] {
        assert_eq!(
            rule_codes_after_conversions(super::apply, &source, &options),
            codes(expected),
            "{source}"
        );
    }
}
