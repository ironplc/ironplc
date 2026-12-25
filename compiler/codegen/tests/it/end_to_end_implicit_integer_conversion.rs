//! End-to-end tests for `--allow-implicit-integer-conversion` (ADR-0079): a
//! value stored in an integer or bit string type that does not hold it keeps
//! its low bits, wherever it is stored.

use ironplc_parser::options::{CompilerOptions, Profile};
use spec_test_macro::spec_test;

use crate::common::assert_run_with;

fn with_flag(profile: Profile) -> CompilerOptions {
    CompilerOptions {
        allow_implicit_integer_conversion: true,
        ..CompilerOptions::from_profile(profile)
    }
}

#[spec_test(REQ_IC_codegen_029)]
#[test]
fn end_to_end_when_integer_stored_in_type_that_does_not_hold_it_then_low_bits() {
    assert_run_with(
        "TYPE TS : STRUCT i : INT; END_STRUCT; END_TYPE
         FUNCTION echo : DINT
         VAR_INPUT x : INT; END_VAR
         VAR_OUTPUT q : DINT; END_VAR
           echo := x; q := 100000;
         END_FUNCTION
         FUNCTION_BLOCK keep
         VAR_INPUT x : INT; END_VAR
         VAR_OUTPUT q : DINT; END_VAR
           q := x;
         END_FUNCTION_BLOCK
         PROGRAM main
         VAR
           d : DINT := 100000; n : DINT := -1; l : LINT := 4295067296;
           t : TS; fb : keep;
           assigned, output, fromLint, field : INT; small : SINT; unsigned : UDINT;
           argument, input, standard, wide : DINT; real_of : REAL;
         END_VAR
           assigned := d; fromLint := l; small := d; unsigned := n;
           t.i := d; field := t.i;
           argument := echo(d, q => output);
           fb(x := d); input := fb.q;
           standard := INT_TO_DINT(d); wide := INT_TO_DINT(l);
           real_of := INT_TO_REAL(d);
         END_PROGRAM",
        &with_flag(Profile::Iec61131_3Ed2),
        &[
            ("assigned", -31072i64),
            ("fromLint", -31072),
            ("small", -96),
            ("unsigned", 4_294_967_295),
            ("field", -31072),
            ("argument", -31072),
            ("output", -31072),
            ("input", -31072),
            ("standard", -31072),
            ("wide", -31072),
        ],
    );
}

#[spec_test(REQ_IC_codegen_029)]
#[test]
fn end_to_end_when_standard_function_input_narrowed_then_real_of_low_bits() {
    assert_run_with(
        "PROGRAM main VAR d : DINT := 100000; r : REAL; END_VAR
           r := INT_TO_REAL(d);
         END_PROGRAM",
        &with_flag(Profile::Iec61131_3Ed2),
        &[("r", -31072.0f32)],
    );
}

/// An operation computes at the type it does without the flag, and its result
/// is narrowed.
#[test]
fn end_to_end_when_flag_then_operation_not_narrowed() {
    assert_run_with(
        "PROGRAM main VAR d : DINT := 100000; i : INT := 1; sum : DINT; low : INT; END_VAR
           sum := d + i; low := d + i;
         END_PROGRAM",
        &with_flag(Profile::Iec61131_3Ed2),
        &[("sum", 100001), ("low", -31071)],
    );
}

/// RuSTy's `TRUNC` returns a `DINT`, which code written for RuSTy passes to
/// an `INT` input.
#[test]
fn end_to_end_when_rusty_trunc_passed_to_int_input_then_converted() {
    assert_run_with(
        "PROGRAM main VAR r : REAL := 200.9; b : BYTE; END_VAR
           b := INT_TO_BYTE(TRUNC(r));
         END_PROGRAM",
        &with_flag(Profile::Rusty),
        &[("b", 200)],
    );
}
