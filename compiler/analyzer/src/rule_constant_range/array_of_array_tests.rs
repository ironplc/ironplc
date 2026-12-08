//! Tests for the values an array of arrays is given as an array initializer
//! for each element (`x : ARRAY[1..2] OF ROW := [[1, 300], [2]]`): each
//! value is checked against the innermost element type, as when the values
//! are listed flat.

use crate::test_helpers::{codes, rule_codes_after_conversions};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use rstest::rstest;

/// No problems.
const OK: &[Problem] = &[];
/// One constant outside its type's range.
const OVERFLOW: &[Problem] = &[Problem::ConstantOverflow];
/// One real literal a `REAL` cannot represent.
const REAL: &[Problem] = &[Problem::RealLiteralOutOfRange];

/// `ROW`, an array of a narrow integer type; `REALS`, an array of `REAL`;
/// `GRID`, an array of `ROW`; and `PAIR`, an array of a structure.
const TYPES: &str = "TYPE
S : STRUCT f : USINT; END_STRUCT;
ROW : ARRAY[1..2] OF USINT;
REALS : ARRAY[1..2] OF REAL;
GRID : ARRAY[1..2] OF ROW;
PAIR : ARRAY[1..2] OF S;
END_TYPE
";

#[rstest]
#[case::variable(
    "PROGRAM main VAR x : ARRAY[1..2] OF ROW := [[1, 2], [3, 300]]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::variable_real(
    "PROGRAM main VAR x : ARRAY[1..2] OF REALS := [[1.0E300]]; END_VAR END_PROGRAM",
    REAL
)]
#[case::variable_in_range(
    "PROGRAM main VAR x : ARRAY[1..2] OF ROW := [[0, 255], 1([255])]; END_VAR END_PROGRAM",
    OK
)]
#[case::variable_repeated(
    "PROGRAM main VAR x : ARRAY[1..2] OF ROW := [2([300])]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::variable_nested_twice(
    "PROGRAM main VAR x : ARRAY[1..2] OF GRID := [[[1], [300]]]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::variable_structure_elements(
    "PROGRAM main VAR x : ARRAY[1..2] OF PAIR := [[(f := 1), (f := 300)]]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::array_type_default("TYPE A : ARRAY[1..2] OF ROW := [[300]]; END_TYPE", OVERFLOW)]
#[case::structure_field_default(
    "TYPE H : STRUCT rows : ARRAY[1..2] OF ROW := [[300]]; END_STRUCT; END_TYPE",
    OVERFLOW
)]
#[case::structure_initializer_member(
    "TYPE H : STRUCT rows : GRID; END_STRUCT; END_TYPE
PROGRAM main VAR h : H := (rows := [[1, 300]]); END_VAR END_PROGRAM",
    OVERFLOW
)]
fn apply_when_array_of_arrays_given_array_initializers_out_of_range_then_err(
    #[case] declarations: &str,
    #[case] expected: &[Problem],
) {
    let program = format!("{TYPES}{declarations}\n");

    assert_eq!(
        rule_codes_after_conversions(super::apply, &program, &CompilerOptions::default()),
        codes(expected)
    );
}
