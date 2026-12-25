//! End-to-end tests for `SHL`, `SHR`, `ROL` and `ROR` of an integer, and for
//! a bit-string count, extensions of the vendor dialects.
//!
//! See `specs/design/bit-shift-operands.md`.

use ironplc_parser::options::{CompilerOptions, Dialect, Profile};
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::common::{assert_run_with, Snapshot};

/// A program that stores `expr` in `result`, of the type of `a`, and
/// `result` widened to an `LREAL` in `x`: a stored value whose bits above its
/// width are wrong does not read back as the value they stand for.
fn program(ty: &str, value: &str, count: &str, expr: &str) -> String {
    format!(
        "PROGRAM main
VAR
    a : {ty} := {value};
    n : {count} := 1;
    result : {ty};
    after : BOOL;
    x : LREAL;
END_VAR
    result := {expr};
    after := TRUE;
    x := result;
END_PROGRAM"
    )
}

/// REQ-BS-codegen-001: the bits move within the width of the type, and the
/// result reads as the type's own number.
#[spec_test(REQ_BS_codegen_001)]
#[rstest]
#[case::shl_sint_into_sign("SINT", "16#40", "SHL(a, 1)", -128.0)]
#[case::shl_sint_drops_bits("SINT", "-1", "SHL(a, 4)", -16.0)]
#[case::shl_sint_positive_again("SINT", "-127", "SHL(a, 1)", 2.0)]
#[case::shl_int_into_sign("INT", "16384", "SHL(a, 1)", -32768.0)]
#[case::shl_dint_into_sign("DINT", "1073741824", "SHL(a, 1)", -2147483648.0)]
#[case::shl_lint("LINT", "-3", "SHL(a, 40)", -3298534883328.0)]
#[case::shl_usint_drops_bits("USINT", "255", "SHL(a, 1)", 254.0)]
#[case::shl_uint_drops_bits("UINT", "65535", "SHL(a, 4)", 65520.0)]
#[case::shr_sint("SINT", "127", "SHR(a, 1)", 63.0)]
#[case::shr_int("INT", "1000", "SHR(a, 3)", 125.0)]
#[case::shr_dint("DINT", "2147483647", "SHR(a, 16)", 32767.0)]
#[case::shr_lint("LINT", "4611686018427387904", "SHR(a, 61)", 2.0)]
#[case::shr_usint_top_bit("USINT", "255", "SHR(a, 1)", 127.0)]
#[case::shr_uint_top_bit("UINT", "65535", "SHR(a, 1)", 32767.0)]
#[case::shr_udint_top_bit("UDINT", "4294967295", "SHR(a, 1)", 2147483647.0)]
#[case::shr_ulint_top_bit("ULINT", "18446744073709551615", "SHR(a, 63)", 1.0)]
#[case::rol_sint("SINT", "16#40", "ROL(a, 1)", -128.0)]
#[case::rol_int_negative("INT", "-32768", "ROL(a, 1)", 1.0)]
#[case::rol_uint("UINT", "16#8001", "ROL(a, 1)", 3.0)]
#[case::rol_dint_negative("DINT", "-2147483648", "ROL(a, 1)", 1.0)]
#[case::ror_sint("SINT", "1", "ROR(a, 1)", -128.0)]
#[case::ror_int("INT", "1", "ROR(a, 1)", -32768.0)]
#[case::ror_int_negative("INT", "-2", "ROR(a, 1)", 32767.0)]
#[case::ror_lint("LINT", "2", "ROR(a, 1)", 1.0)]
#[case::shr_of_shl("SINT", "127", "SHR(SHL(a, 2) + 100, 1)", 48.0)]
#[case::literal_value("INT", "0", "SHL(1, n)", 2.0)]
fn end_to_end_req_bs_001_when_integer_shifted_then_moves_bits_in_its_width(
    #[case] ty: &str,
    #[case] value: &str,
    #[case] expr: &str,
    #[case] expected: f64,
    #[values(Dialect::Rusty, Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    let source = if ty == "LINT" || ty == "ULINT" {
        // An LINT does not widen to LREAL.
        program(ty, value, "INT", expr)
            .replace("x := result;", &format!("x := {ty}_TO_LREAL(result);"))
    } else {
        program(ty, value, "INT", expr)
    };
    assert_run_with::<f64>(
        &source,
        &CompilerOptions::from_dialect(dialect),
        &[("x", expected)],
    );
}

/// REQ-BS-codegen-002: under `trap`, `SHR` of a negative integer of any width
/// stops the program before it stores a result.
#[spec_test(REQ_BS_codegen_002)]
#[rstest]
fn end_to_end_req_bs_002_when_negative_shifted_right_under_trap_then_traps(
    #[values("SINT", "INT", "DINT", "LINT")] ty: &str,
    #[values("SHR(a, 1)", "SHR(a, 0)", "SHR(a, n)")] expr: &str,
) {
    let source = program(ty, "-8", "INT", expr).replace("x := result;", "");
    // The strict default is `trap`, whatever turns the extension on.
    let options = CompilerOptions {
        allow_integer_bit_shift: true,
        ..CompilerOptions::default()
    };
    let (snapshot, fault) = Snapshot::try_run(&source, &options);
    assert_eq!(fault.map(|fault| fault.trap.v_code()), Some("V4011"));
    assert_eq!(snapshot.read_as::<i32>("after"), 0);
}

/// REQ-BS-codegen-002: the vendor profiles fill with the sign bit, at every
/// width, so a shift by one of -1 stays -1.
#[spec_test(REQ_BS_codegen_002)]
#[rstest]
#[case::by_one("SHR(a, 1)", "-8", -4.0)]
#[case::rounds_down("SHR(a, 1)", "-7", -4.0)]
#[case::minus_one("SHR(a, 1)", "-1", -1.0)]
#[case::all_bits_shifted_out("SHR(a, 7)", "-128", -1.0)]
#[case::by_zero("SHR(a, 0)", "-8", -8.0)]
#[case::not_negative("SHR(a, 1)", "8", 4.0)]
#[case::of_expression("SHR(a - 4, 1)", "3", -1.0)]
fn end_to_end_req_bs_002_when_negative_shifted_right_in_vendor_profile_then_sign_fills(
    #[case] expr: &str,
    #[case] value: &str,
    #[case] expected: f64,
    #[values("SINT", "INT", "DINT", "LINT")] ty: &str,
    #[values(Profile::Rusty, Profile::Codesys, Profile::TwinCat)] profile: Profile,
) {
    let source = program(ty, value, "INT", expr)
        .replace("x := result;", &format!("x := {ty}_TO_LREAL(result);"));
    assert_run_with::<f64>(
        &source,
        &CompilerOptions::from_profile(profile),
        &[("x", expected)],
    );
}

/// REQ-BS-codegen-003: a bit-string count is the unsigned integer it holds,
/// at each width of the count and of the value.
#[spec_test(REQ_BS_codegen_003)]
#[rstest]
#[case::word_shr("WORD", "16#F000", "SHR(a, n)", 0x7800)]
#[case::word_shl("WORD", "16#8001", "SHL(a, n)", 2)]
#[case::byte_rol("BYTE", "16#81", "ROL(a, n)", 3)]
#[case::dword_ror("DWORD", "2", "ROR(a, n)", 1)]
#[case::lword_shr("LWORD", "16#8000000000000000", "SHR(a, n)", 0x4000_0000_0000_0000)]
#[case::int_shr("UINT", "10", "SHR(a, n)", 5)]
#[case::typed_literal("WORD", "16#F000", "SHR(a, BYTE#4)", 0x0F00)]
fn end_to_end_req_bs_003_when_count_is_bit_string_then_shifts_by_it(
    #[case] ty: &str,
    #[case] value: &str,
    #[case] expr: &str,
    #[case] expected: i64,
    #[values("BYTE", "WORD", "DWORD")] count: &str,
) {
    let source = program(ty, value, count, expr)
        .replace("x : LREAL;", "x : LWORD;")
        .replace(
            "x := result;",
            &match ty {
                "UINT" => "x := UINT_TO_LWORD(result);".to_owned(),
                _ => "x := result;".to_owned(),
            },
        );
    assert_run_with::<i64>(
        &source,
        &CompilerOptions::from_dialect(Dialect::TwinCat),
        &[("x", expected)],
    );
}
