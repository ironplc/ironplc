//! End-to-end tests for arithmetic operators on the time and date types.
//!
//! An operator on a Table 30 pair compiles through the typed routine its
//! typed call compiles through, so it computes in the units each type is
//! stored in: milliseconds for `TIME` and `TIME_OF_DAY`, seconds for `DATE`
//! and `DATE_AND_TIME` (ADR-0025). Each test is named for the requirement of
//! `specs/design/arithmetic-operator-overloads.md` it covers.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::common::{assert_run, assert_run_with, datetime, time, Duration};

/// REQ-AO-codegen-002: `dt + t` (here `stamp + t`) converts the duration from milliseconds to
/// seconds, as `ADD_DT_TIME` does.
#[spec_test(REQ_AO_codegen_002)]
#[rstest]
#[case::operator("stamp + t")]
#[case::typed_call("ADD_DT_TIME(stamp, t)")]
fn end_to_end_req_ao_002_when_dt_plus_time_then_adds_seconds(#[case] expr: &str) {
    let source = format!(
        "
PROGRAM main
  VAR
    result : DATE_AND_TIME;
    stamp : DATE_AND_TIME := DT#2000-01-01-00:00:00;
    t : TIME := T#1h;
  END_VAR
  result := {expr};
END_PROGRAM"
    );
    assert_run(&source, &[("result", datetime!(2000-01-01 1:00))]);
}

/// REQ-AO-codegen-003: `t * r` with a `REAL` factor promotes to floating
/// point, as `MUL_TIME` does.
#[spec_test(REQ_AO_codegen_003)]
#[rstest]
#[case::operator("t * r")]
#[case::typed_call("MUL_TIME(t, r)")]
fn end_to_end_req_ao_003_when_time_times_real_then_scales(#[case] expr: &str) {
    let source = format!(
        "
PROGRAM main
  VAR
    result : TIME;
    t : TIME := T#1s;
    r : REAL := 1.5;
  END_VAR
  result := {expr};
END_PROGRAM"
    );
    assert_run(&source, &[("result", Duration::milliseconds(1500))]);
}

/// REQ-AO-codegen-004: `d1 - d2` on `DATE` is a `TIME` in milliseconds.
#[spec_test(REQ_AO_codegen_004)]
#[rstest]
#[case::operator("d1 - d2")]
#[case::typed_call("SUB_DATE_DATE(d1, d2)")]
fn end_to_end_req_ao_004_when_date_minus_date_then_time_in_ms(#[case] expr: &str) {
    let source = format!(
        "
PROGRAM main
  VAR
    result : TIME;
    d1 : DATE := D#2000-01-02;
    d2 : DATE := D#2000-01-01;
  END_VAR
  result := {expr};
END_PROGRAM"
    );
    assert_run(&source, &[("result", Duration::days(1))]);
}

/// REQ-AO-codegen-005: the long forms compute at 64 bits, and a short
/// operand is widened by its signedness.
#[spec_test(REQ_AO_codegen_005)]
#[rstest]
// 60 days does not fit a 32-bit TIME.
#[case::beyond_32_bits("LTIME", "lt30d + lt30d", Duration::days(60))]
// A negative short TIME is sign-extended: 2h + (-5s).
#[case::short_time_sign_extended(
    "LTIME",
    "lt2h + t",
    Duration::hours(2) - Duration::seconds(5)
)]
#[case::short_time_on_left("LTIME", "t + lt2h", Duration::hours(2) - Duration::seconds(5))]
// A DATE_AND_TIME past 2038 does not fit in an i32; it is zero-extended.
#[case::short_date_zero_extended("LTIME", "ldt_late - dt_late", Duration::hours(1))]
#[case::long_scaled_by_real("LTIME", "lt2h * r", Duration::hours(3))]
fn end_to_end_req_ao_005_when_long_form_then_computes_at_64_bits(
    #[case] result_type: &str,
    #[case] expr: &str,
    #[case] expected: Duration,
) {
    let source = format!(
        "
PROGRAM main
  VAR
    result : {result_type};
    lt30d : LTIME := LTIME#30d;
    lt2h : LTIME := LTIME#2h;
    t : TIME := T#-5s;
    ldt_late : LDATE_AND_TIME := LDT#2100-01-01-01:00:00;
    dt_late : DATE_AND_TIME := DT#2100-01-01-00:00:00;
    r : REAL := 1.5;
  END_VAR
  result := {expr};
END_PROGRAM"
    );
    assert_run_with(
        &source,
        &CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        &[("result", expected)],
    );
}

/// REQ-AO-codegen-009: an extensible call folds through the typed routine,
/// computing what the operator expression folded from the left computes.
#[spec_test(REQ_AO_codegen_009)]
#[rstest]
#[case::add_times("ADD(t1, t2, t3)", Duration::seconds(6))]
#[case::add_times_operator("t1 + t2 + t3", Duration::seconds(6))]
#[case::mul_time("MUL(t1, d, d)", Duration::seconds(9))]
fn end_to_end_req_ao_009_when_extensible_call_on_times_then_folds(
    #[case] expr: &str,
    #[case] expected: Duration,
) {
    assert_run(
        &extensible_call_program("TIME", expr),
        &[("result", expected)],
    );
}

/// REQ-AO-codegen-009 for a `TIME_OF_DAY`: 10:00:00 + 1s + 2s.
#[spec_test(REQ_AO_codegen_009)]
fn end_to_end_req_ao_009_when_extensible_call_on_tod_then_folds() {
    assert_run(
        &extensible_call_program("TIME_OF_DAY", "ADD(clock, t1, t2)"),
        &[("result", time!(10:00:03))],
    );
}

/// A program assigning `expr` to `result` of `result_type`, with operands of
/// `TIME`, `TIME_OF_DAY` and `DINT`.
fn extensible_call_program(result_type: &str, expr: &str) -> String {
    format!(
        "
PROGRAM main
  VAR
    result : {result_type};
    t1 : TIME := T#1s;
    t2 : TIME := T#2s;
    t3 : TIME := T#3s;
    clock : TIME_OF_DAY := TOD#10:00:00;
    d : DINT := 3;
  END_VAR
  result := {expr};
END_PROGRAM"
    )
}

/// REQ-AO-codegen-007: operands of different widths compute at the result
/// type, the narrower one converted first.
#[spec_test(REQ_AO_codegen_007)]
fn end_to_end_req_ao_007_when_int_plus_real_then_adds_as_real() {
    assert_run::<f32>(
        "
PROGRAM main
  VAR
    x : REAL;
    i : INT := 3;
    r : REAL := 1.5;
  END_VAR
  x := i + r;
END_PROGRAM",
        &[("x", 4.5)],
    );
}

/// REQ-AO-codegen-013: an `INT` beside a real literal computes at `REAL`,
/// in either order and in the function form.
#[spec_test(REQ_AO_codegen_013)]
#[rstest]
#[case::literal_right("i * 1.5")]
#[case::literal_left("1.5 * i")]
#[case::function_form("MUL(i, 1.5)")]
fn end_to_end_req_ao_013_when_int_times_real_literal_then_computes_as_real(#[case] expr: &str) {
    let source = format!(
        "
PROGRAM main
  VAR
    x : REAL;
    i : INT := 3;
  END_VAR
  x := {expr};
END_PROGRAM"
    );
    assert_run::<f32>(&source, &[("x", 4.5)]);
}

/// REQ-AO-codegen-013: a sensor reading scaled by real literals (#2067)
/// computes at `REAL` from the first step.
#[spec_test(REQ_AO_codegen_013)]
fn end_to_end_req_ao_013_when_int_scaled_by_real_literals_then_computes_as_real() {
    assert_run::<f32>(
        "
PROGRAM main
  VAR
    temperature : REAL;
    sensor : INT := 32767;
  END_VAR
  temperature := sensor / 32767.0 * 150.0 - 50.0;
END_PROGRAM",
        &[("temperature", 100.0)],
    );
}

/// REQ-AO-codegen-007: a `UDINT` operand of a `LINT` operation is
/// zero-extended before the 64-bit add.
#[spec_test(REQ_AO_codegen_007)]
fn end_to_end_req_ao_007_when_udint_plus_lint_then_adds_at_64_bits() {
    assert_run::<i64>(
        "
PROGRAM main
  VAR
    x : LINT;
    u : UDINT := 4000000000;
    l : LINT := 1;
  END_VAR
  x := u + l;
END_PROGRAM",
        &[("x", 4_000_000_001)],
    );
}

/// REQ-AO-codegen-008: a `DINT * DINT` product assigned to a `LINT` is
/// computed at 32 bits, as its operands' type, and widened: 100000 squared
/// wraps to 1410065408.
#[spec_test(REQ_AO_codegen_008)]
fn end_to_end_req_ao_008_when_dint_product_assigned_to_lint_then_wraps_at_32_bits() {
    assert_run::<i64>(
        "
PROGRAM main
  VAR
    l : LINT;
    d1 : DINT := 100000;
    d2 : DINT := 100000;
  END_VAR
  l := d1 * d2;
END_PROGRAM",
        &[("l", 1_410_065_408)],
    );
}

/// REQ-AO-codegen-010: `UDINT / UDINT` divides unsigned whatever the
/// target's signedness.
#[spec_test(REQ_AO_codegen_010)]
fn end_to_end_req_ao_010_when_udint_quotient_assigned_to_lint_then_divides_unsigned() {
    assert_run::<i64>(
        "
PROGRAM main
  VAR
    l : LINT;
    u1 : UDINT := 4000000000;
    u2 : UDINT := 2;
  END_VAR
  l := u1 / u2;
END_PROGRAM",
        &[("l", 2_000_000_000)],
    );
}

/// REQ-AO-codegen-011: the function form computes each fold step as the
/// operator expression does.
#[spec_test(REQ_AO_codegen_011)]
#[rstest]
#[case::operator("i + r")]
#[case::function_form("ADD(i, r)")]
fn end_to_end_req_ao_011_when_add_call_on_int_and_real_then_adds_as_real(#[case] expr: &str) {
    let source = format!(
        "
PROGRAM main
  VAR
    x : REAL;
    i : INT := 3;
    r : REAL := 1.5;
  END_VAR
  x := {expr};
END_PROGRAM"
    );
    assert_run::<f32>(&source, &[("x", 4.5)]);
}

/// REQ-AO-codegen-011: an extensible call widens step by step: INT + REAL is
/// REAL, and REAL + LREAL is LREAL.
#[spec_test(REQ_AO_codegen_011)]
fn end_to_end_req_ao_011_when_add_call_widens_per_step_then_computes_at_widest() {
    assert_run::<f64>(
        "
PROGRAM main
  VAR
    x : LREAL;
    i : INT := 3;
    r : REAL := 1.5;
    lr : LREAL := 2.25;
  END_VAR
  x := ADD(i, r, lr);
END_PROGRAM",
        &[("x", 6.75)],
    );
}

/// Bit-string arithmetic under a dialect that allows it computes at the bit
/// string's width: `BYTE#255 + 1` wraps to 0.
#[test]
fn end_to_end_when_byte_plus_one_under_codesys_then_wraps() {
    assert_run_with::<i32>(
        "
PROGRAM main
  VAR
    b : BYTE := 255;
  END_VAR
  b := b + 1;
END_PROGRAM",
        &CompilerOptions::from_dialect(Dialect::Codesys),
        &[("b", 0)],
    );
}

/// REQ-AO-codegen-014: `MOD` on a bit string is the unsigned remainder in
/// both spellings: a value with its top bit set is not negative.
#[spec_test(REQ_AO_codegen_014)]
#[rstest]
#[case::byte("BYTE", "16#FF", "10", 5)]
#[case::word("WORD", "16#FFFF", "10", 5)]
// 4294967295; as a signed integer the remainder is -1.
#[case::dword("DWORD", "16#FFFFFFFF", "10", 5)]
#[case::dword_divisor("DWORD", "16#FFFFFFFF", "16#80000000", 0x7FFF_FFFF)]
// 18446744073709551615; as a signed integer the remainder is -1.
#[case::lword("LWORD", "16#FFFFFFFFFFFFFFFF", "10", 5)]
fn end_to_end_req_ao_014_when_mod_on_bit_string_then_unsigned_remainder(
    #[case] operand_type: &str,
    #[case] dividend: &str,
    #[case] divisor: &str,
    #[case] expected: i64,
    #[values("a MOD b", "MOD(a, b)")] expr: &str,
    #[values(Dialect::Rusty, Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    let source = format!(
        "
PROGRAM main
  VAR
    a : {operand_type} := {dividend};
    b : {operand_type} := {divisor};
    result : {operand_type};
    x : LWORD;
  END_VAR
  result := {expr};
  x := result;
END_PROGRAM"
    );
    assert_run_with(
        &source,
        &CompilerOptions::from_dialect(dialect),
        &[("x", expected)],
    );
}

/// REQ-AO-codegen-014: a narrower bit string is zero-extended to the type
/// the remainder is computed at.
#[spec_test(REQ_AO_codegen_014)]
#[rstest]
#[case::operator("b MOD d")]
#[case::function_form("MOD(b, d)")]
fn end_to_end_req_ao_014_when_mod_on_two_widths_then_zero_extends(#[case] expr: &str) {
    let source = format!(
        "
PROGRAM main
  VAR
    x : LWORD;
    b : BYTE := 16#FF;
    d : LWORD := 16#100;
  END_VAR
  x := {expr};
END_PROGRAM"
    );
    assert_run_with::<i64>(
        &source,
        &CompilerOptions::from_dialect(Dialect::Codesys),
        &[("x", 255)],
    );
}

/// REQ-AO-codegen-011: `MOD(i, l)` computes at the wider type, as `i MOD l`
/// does.
#[spec_test(REQ_AO_codegen_011)]
#[rstest]
#[case::operator("i MOD l")]
#[case::function_form("MOD(i, l)")]
fn end_to_end_req_ao_011_when_mod_on_int_and_lint_then_computes_at_lint(#[case] expr: &str) {
    let source = format!(
        "
PROGRAM main
  VAR
    x : LINT;
    i : INT := -7;
    l : LINT := 5000000000;
  END_VAR
  x := {expr};
END_PROGRAM"
    );
    assert_run::<i64>(&source, &[("x", -7)]);
}
