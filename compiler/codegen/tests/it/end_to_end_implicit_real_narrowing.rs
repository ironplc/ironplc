//! End-to-end tests for `--allow-implicit-real-narrowing` (ADR-0083): an
//! `LREAL` stored in a `REAL` becomes the nearest `REAL`, wherever it is
//! stored.

use ironplc_parser::options::{CompilerOptions, Profile};
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::common::assert_run_with;

fn with_flag(profile: Profile) -> CompilerOptions {
    CompilerOptions {
        allow_implicit_real_narrowing: true,
        ..CompilerOptions::from_profile(profile)
    }
}

#[spec_test(REQ_IC_codegen_030)]
#[rstest]
#[case::rounded("0.1", 0.1)]
#[case::integer_real_cannot_hold("16777217.0", 16_777_216.0)]
#[case::underflow("1.0E-300", 0.0)]
#[case::overflow("1.0E300", f32::INFINITY)]
#[case::negative_overflow("-1.0E300", f32::NEG_INFINITY)]
fn end_to_end_when_lreal_stored_in_real_then_nearest_real(
    #[case] value: &str,
    #[case] expected: f32,
) {
    let source = format!(
        "TYPE TS : STRUCT r : REAL; END_STRUCT; END_TYPE
         FUNCTION echo : REAL
         VAR_INPUT x : REAL; END_VAR
           echo := x;
         END_FUNCTION
         FUNCTION wide : LREAL
         VAR_INPUT x : LREAL; END_VAR
         VAR_OUTPUT q : LREAL; END_VAR
           wide := x; q := x;
         END_FUNCTION
         FUNCTION_BLOCK keep
         VAR_INPUT x : REAL; END_VAR
         VAR_OUTPUT q : REAL; END_VAR
           q := x;
         END_FUNCTION_BLOCK
         PROGRAM main
         VAR
           l : LREAL := {value}; unused : LREAL;
           t : TS; a : ARRAY[0..1] OF REAL; fb : keep;
           assigned, element, field, argument, input, output, result : REAL;
         END_VAR
           assigned := l;
           a[1] := l; element := a[1];
           t.r := l; field := t.r;
           argument := echo(l);
           fb(x := l); input := fb.q;
           unused := wide(l, q => output);
           result := wide(l);
         END_PROGRAM"
    );
    assert_run_with(
        &source,
        &with_flag(Profile::Iec61131_3Ed2),
        &[
            ("assigned", expected),
            ("element", expected),
            ("field", expected),
            ("argument", expected),
            ("input", expected),
            ("output", expected),
            ("result", expected),
        ],
    );
}

/// The argument is rounded to a `REAL` before the function reads it, which an
/// `LREAL` input would not do: 16777217 is no `REAL`.
#[spec_test(REQ_IC_codegen_030)]
#[test]
fn end_to_end_when_standard_function_reads_lreal_as_real_then_rounded_first() {
    assert_run_with(
        "PROGRAM main
         VAR l : LREAL := 16777217.0; rounded, exact : DINT; END_VAR
           rounded := REAL_TO_DINT(l);
           exact := LREAL_TO_DINT(l);
         END_PROGRAM",
        &with_flag(Profile::Iec61131_3Ed2),
        &[("rounded", 16_777_216), ("exact", 16_777_217)],
    );
}

/// An operation computes at the type it does without the flag, and its result
/// is rounded: as a `REAL`, the sum would be 0.
#[test]
fn end_to_end_when_flag_then_operation_computed_at_lreal() {
    assert_run_with(
        "PROGRAM main
         VAR l : LREAL := 16777217.0; r : REAL := 16777216.0; difference : REAL; END_VAR
           difference := l - r;
         END_PROGRAM",
        &with_flag(Profile::Iec61131_3Ed2),
        &[("difference", 1.0f32)],
    );
}

/// TwinCAT's `EXPT` returns an `LREAL` whatever its arguments are, and code
/// written for TwinCAT stores its result in a `REAL`.
#[test]
fn end_to_end_when_twincat_expt_result_stored_in_real_then_rounded() {
    assert_run_with(
        "PROGRAM main VAR x : REAL := 2.0; root : REAL; END_VAR
           root := EXPT(x, 0.5);
         END_PROGRAM",
        &with_flag(Profile::TwinCat),
        &[("root", std::f32::consts::SQRT_2)],
    );
}

#[test]
fn end_to_end_when_twincat_expt_result_passed_to_real_input_then_converted() {
    assert_run_with(
        "PROGRAM main VAR x : REAL := 2.0; cube : INT; END_VAR
           cube := REAL_TO_INT(EXPT(x, 3.0));
         END_PROGRAM",
        &with_flag(Profile::TwinCat),
        &[("cube", 8)],
    );
}
