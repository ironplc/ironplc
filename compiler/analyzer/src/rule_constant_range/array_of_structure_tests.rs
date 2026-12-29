//! Tests for the fields an element of an array of structures is given
//! (`x : ARRAY[1..2] OF S := [(f := 300)]`): each value is checked against
//! the type of the field it initializes, as in a structure initializer.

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

/// A structure `S` with fields of a narrow integer type, a `REAL`, a
/// nested structure and an array, and `ROW`, an array of it.
const TYPES: &str = "TYPE
P : STRUCT i : USINT; END_STRUCT;
S : STRUCT f : USINT; r : REAL; p : P; a : ARRAY[1..2] OF USINT; END_STRUCT;
ROW : ARRAY[1..2] OF S;
END_TYPE
";

#[rstest]
#[case::variable(
    "PROGRAM main VAR x : ARRAY[1..2] OF S := [(f := 1), (f := 300)]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::variable_real(
    "PROGRAM main VAR x : ARRAY[1..2] OF S := [(r := 1.0E300)]; END_VAR END_PROGRAM",
    REAL
)]
#[case::variable_in_range(
    "PROGRAM main VAR x : ARRAY[1..2] OF S := [(f := 255, r := 1.0)]; END_VAR END_PROGRAM",
    OK
)]
#[case::variable_repeated(
    "PROGRAM main VAR x : ARRAY[1..2] OF S := [2((f := 300))]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::variable_nested_structure(
    "PROGRAM main VAR x : ARRAY[1..2] OF S := [(p := (i := 300))]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::variable_array_field(
    "PROGRAM main VAR x : ARRAY[1..2] OF S := [(a := [1, 300])]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::variable_of_named_array(
    "PROGRAM main VAR x : ROW := [(f := 300)]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::variable_array_of_arrays(
    "PROGRAM main VAR x : ARRAY[1..2] OF ROW := [(f := 1), (f := 300)]; END_VAR END_PROGRAM",
    OVERFLOW
)]
#[case::array_type_default("TYPE A : ARRAY[1..2] OF S := [(f := 300)]; END_TYPE", OVERFLOW)]
#[case::structure_field_default(
    "TYPE H : STRUCT items : ARRAY[1..2] OF S := [(f := 300)]; END_STRUCT; END_TYPE",
    OVERFLOW
)]
#[case::structure_initializer_member(
    "TYPE H : STRUCT items : ROW; END_STRUCT; END_TYPE
PROGRAM main VAR h : H := (items := [(f := 300)]); END_VAR END_PROGRAM",
    OVERFLOW
)]
fn apply_when_array_of_structures_initializer_out_of_range_then_err(
    #[case] declarations: &str,
    #[case] expected: &[Problem],
) {
    let program = format!("{TYPES}{declarations}\n");

    assert_eq!(
        rule_codes_after_conversions(super::apply, &program, &CompilerOptions::default()),
        codes(expected)
    );
}
