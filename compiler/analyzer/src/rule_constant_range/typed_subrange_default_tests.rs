//! Tests for an integer written with its type as the default of a subrange: it
//! must be a value the subrange has.

use crate::test_helpers::{codes, rule_codes_after_conversions};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;

const OK: &[Problem] = &[];
const OVERFLOW: &[Problem] = &[Problem::ConstantOverflow];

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
