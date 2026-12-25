//! Tests for an `LREAL#` literal where a `REAL` is stored: the prefix does
//! not make a value beyond `REAL` one the `REAL` can hold, so an initial
//! value is reported as an untyped one is (P2040), in every dialect.

use crate::test_helpers::{codes, rule_codes_after_conversions};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;
use spec_test_macro::spec_test;

/// No problems.
const OK: &[Problem] = &[];
/// One real literal a `REAL` cannot represent.
const REAL: &[Problem] = &[Problem::RealLiteralOutOfRange];

const TYPES: &str = "TYPE
R : REAL;
S : STRUCT r : REAL; a : ARRAY[1..2] OF REAL; END_STRUCT;
END_TYPE
FUNCTION_BLOCK B
VAR_INPUT r : REAL; END_VAR
END_FUNCTION_BLOCK
";

/// The problem codes this rule reports for `declarations` in `dialect`.
fn problems_of(declarations: &str, dialect: Dialect) -> Vec<String> {
    rule_codes_after_conversions(
        super::apply,
        &format!("{TYPES}{declarations}"),
        &CompilerOptions::from_dialect(dialect),
    )
}

#[spec_test(REQ_IC_analyzer_149)]
#[rstest]
#[case::variable("PROGRAM main VAR x : REAL := LREAL#1.0E300; END_VAR END_PROGRAM")]
#[case::negated("PROGRAM main VAR x : REAL := -LREAL#1.0E300; END_VAR END_PROGRAM")]
#[case::constant("PROGRAM main VAR CONSTANT x : REAL := LREAL#1.0E300; END_VAR END_PROGRAM")]
#[case::alias("PROGRAM main VAR x : R := LREAL#1.0E300; END_VAR END_PROGRAM")]
#[case::located("PROGRAM main VAR x AT %MD0 : REAL := LREAL#1.0E300; END_VAR END_PROGRAM")]
#[case::array_element(
    "PROGRAM main VAR x : ARRAY[1..2] OF REAL := [0.0, LREAL#1.0E300]; END_VAR END_PROGRAM"
)]
#[case::repeated_array_element(
    "PROGRAM main VAR x : ARRAY[1..2] OF REAL := [2(LREAL#1.0E300)]; END_VAR END_PROGRAM"
)]
#[case::structure_field("PROGRAM main VAR x : S := (r := LREAL#1.0E300); END_VAR END_PROGRAM")]
#[case::structure_array_field(
    "PROGRAM main VAR x : S := (a := [LREAL#1.0E300, 0.0]); END_VAR END_PROGRAM"
)]
#[case::array_of_structures(
    "PROGRAM main VAR x : ARRAY[1..2] OF S := [(r := LREAL#1.0E300)]; END_VAR END_PROGRAM"
)]
#[case::block_instance("PROGRAM main VAR x : B := (r := LREAL#1.0E300); END_VAR END_PROGRAM")]
#[case::block_input(
    "FUNCTION_BLOCK F VAR_INPUT x : REAL := LREAL#1.0E300; END_VAR END_FUNCTION_BLOCK"
)]
#[case::global(
    "PROGRAM main END_PROGRAM
CONFIGURATION c VAR_GLOBAL g : REAL := LREAL#1.0E300; END_VAR
RESOURCE res ON PLC PROGRAM p : main; END_RESOURCE END_CONFIGURATION"
)]
#[case::type_default("TYPE D : REAL := LREAL#1.0E300; END_TYPE")]
#[case::field_default("TYPE D : STRUCT r : REAL := LREAL#1.0E300; END_STRUCT; END_TYPE")]
#[case::array_type_default("TYPE D : ARRAY[1..2] OF REAL := [LREAL#1.0E300, 0.0]; END_TYPE")]
#[case::structure_type_default("TYPE D : S := (r := LREAL#1.0E300); END_TYPE")]
fn apply_when_lreal_prefixed_initial_value_beyond_real_then_p2040(
    #[case] declarations: &str,
    #[values(
        Dialect::Iec61131_3Ed2,
        Dialect::Rusty,
        Dialect::Codesys,
        Dialect::TwinCat
    )]
    dialect: Dialect,
) {
    assert_eq!(problems_of(declarations, dialect), codes(REAL));
}

#[spec_test(REQ_IC_analyzer_149)]
#[rstest]
#[case::rounded("REAL", "LREAL#0.1", OK)]
#[case::underflow("REAL", "LREAL#1.0E-300", OK)]
#[case::largest_real("REAL", "LREAL#3.4028235E38", OK)]
#[case::above_largest_real("REAL", "LREAL#3.5E38", REAL)]
#[case::below_lowest_real("REAL", "LREAL#-3.5E38", REAL)]
#[case::lreal_variable("LREAL", "LREAL#1.0E300", OK)]
fn apply_when_lreal_prefixed_initial_value_then_checked_against_variable(
    #[case] declared: &str,
    #[case] value: &str,
    #[case] expected: &[Problem],
) {
    let program = format!("PROGRAM main VAR x : {declared} := {value}; END_VAR END_PROGRAM");
    assert_eq!(
        problems_of(&program, Dialect::Iec61131_3Ed2),
        codes(expected)
    );
}

/// A comparison stores nothing. With an `LREAL#` literal it compares at
/// `LREAL`, and with an untyped one at the `REAL` of the other operand.
#[rstest]
#[case::prefixed("b := r < LREAL#1.0E300;", OK)]
#[case::prefixed_first("b := LREAL#1.0E300 > r;", OK)]
#[case::untyped("b := r < 1.0E300;", REAL)]
fn apply_when_real_compared_with_literal_then_checked_at_type_compared_at(
    #[case] statement: &str,
    #[case] expected: &[Problem],
) {
    let program = format!("PROGRAM main VAR r : REAL; b : BOOL; END_VAR {statement} END_PROGRAM");
    assert_eq!(
        problems_of(&program, Dialect::Iec61131_3Ed2),
        codes(expected)
    );
}
