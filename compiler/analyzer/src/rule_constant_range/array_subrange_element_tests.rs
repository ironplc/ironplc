//! Tests for the constants given to an array whose element type is a
//! subrange spelled in place (`x : ARRAY[1..3] OF UINT(1..10)`): each is
//! checked against the subrange, as it is for an array of a named subrange
//! type, whether it initializes an element or is assigned to one.

use crate::test_helpers::{codes, rule_codes_after_conversions};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use rstest::rstest;

/// No problems.
const OK: &[Problem] = &[];
/// One constant outside its type's range.
const OVERFLOW: &[Problem] = &[Problem::ConstantOverflow];

/// The extension, and constant bounds, as TwinCAT has them.
fn options() -> CompilerOptions {
    CompilerOptions {
        allow_array_subrange_element: true,
        allow_constant_type_params: true,
        ..CompilerOptions::default()
    }
}

#[rstest]
#[case::initializer_in_range(
    "PROGRAM main VAR x : ARRAY[1..3] OF UINT(1..10) := [1, 2(10)]; END_VAR END_PROGRAM",
    OK
)]
#[case::initializer_above(
    "PROGRAM main VAR x : ARRAY[1..3] OF UINT(1..10) := [3(20)]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::initializer_below(
    "PROGRAM main VAR x : ARRAY[1..3] OF INT(-5..5) := [1, -6]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::constant_bound(
    "VAR_GLOBAL CONSTANT MaxValue : UINT := 10; END_VAR
PROGRAM main VAR x : ARRAY[1..3] OF UINT(1..MaxValue) := [11]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::array_type_default("TYPE A : ARRAY[1..2] OF UINT(1..10) := [0]; END_TYPE", OVERFLOW)]
#[case::structure_field_default(
    "TYPE S : STRUCT f : ARRAY[1..2] OF UINT(1..10) := [30]; END_STRUCT; END_TYPE",
    OVERFLOW
)]
#[case::assignment_in_range(
    "PROGRAM main VAR x : ARRAY[1..3] OF UINT(1..10); END_VAR x[1] := 10; END_PROGRAM",
    OK
)]
#[case::assignment_out_of_range(
    "PROGRAM main VAR x : ARRAY[1..3] OF UINT(1..10); END_VAR x[1] := 20; END_PROGRAM",
    OVERFLOW
)]
fn apply_when_array_subrange_element_given_constant_then_checked_against_subrange(
    #[case] program: &str,
    #[case] expected: &[Problem],
) {
    assert_eq!(
        rule_codes_after_conversions(super::apply, program, &options()),
        codes(expected)
    );
}
