//! End-to-end integration tests for the BCD_TO_INT and INT_TO_BCD functions.
//!
//! What each does with input that is not BCD, or with a value that has more
//! digits than its bit string holds, is a behavior policy (ADR-0049):
//! `--policy-bcd-invalid-digit` and `--policy-bcd-overflow`, both `trap` by
//! default in every dialect.

use ironplc_parser::options::{BcdInvalidDigit, BcdOverflow, CompilerOptions};
use rstest::rstest;

use crate::common::{bit_string_options, Snapshot};

/// BCD_TO_INT decodes a packed-BCD bit string into its decimal value. Kept as
/// a parametrized table rather than a property test (no verified Rust BCD
/// oracle). Each case is (bit-string type, result type, hex BCD literal,
/// decoded decimal).
#[rstest]
#[case::byte("BYTE", "USINT", "42", 42)]
#[case::word("WORD", "UINT", "1234", 1234)]
#[case::byte_zero("BYTE", "USINT", "00", 0)]
fn bcd_to_int(
    #[case] bit_ty: &str,
    #[case] result_ty: &str,
    #[case] hex: &str,
    #[case] expected: i32,
) {
    let source = format!(
        "
PROGRAM main
  VAR
    bcd_val : {bit_ty};
    result : {result_ty};
  END_VAR
  bcd_val := {bit_ty}#16#{hex};
  result := BCD_TO_INT(bcd_val);
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &CompilerOptions::default());
    assert_eq!(snapshot.read_as::<i32>("result"), expected);
}

/// An integer literal given to BCD_TO_INT, where the dialect lets one stand
/// for a bit string, is the DWORD it spells (REQ-IC-analyzer-118): `18` is
/// 16#12, decoded at 32 bits.
#[rstest]
#[case::hexadecimal("16#1234", 1234)]
#[case::decimal("18", 12)]
fn run_when_bcd_to_int_of_integer_literal_then_decoded_as_dword(
    #[case] literal: &str,
    #[case] expected: i32,
) {
    let source = format!(
        "PROGRAM main VAR result : DINT; END_VAR result := BCD_TO_INT({literal}); END_PROGRAM"
    );
    let options = bit_string_options();
    let snapshot = Snapshot::run(&source, &options);
    assert_eq!(snapshot.read_as::<i32>("result"), expected);
}

/// INT_TO_BCD encodes a decimal value into a packed-BCD bit string. Each case
/// is (input type, result bit-string type, decimal input, expected packed-BCD).
#[rstest]
#[case::usint("USINT", "BYTE", "42", 0x42)]
#[case::uint("UINT", "WORD", "1234", 0x1234)]
fn int_to_bcd(
    #[case] int_ty: &str,
    #[case] result_ty: &str,
    #[case] dec: &str,
    #[case] expected: i32,
) {
    let source = format!(
        "
PROGRAM main
  VAR
    int_val : {int_ty};
    result : {result_ty};
  END_VAR
  int_val := {int_ty}#{dec};
  result := INT_TO_BCD(int_val);
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &CompilerOptions::default());
    assert_eq!(snapshot.read_as::<i32>("result"), expected);
}

#[test]
fn end_to_end_when_bcd_to_int_roundtrip_then_matches() {
    let source = "
PROGRAM main
  VAR
    original : USINT;
    bcd_val : BYTE;
    result : USINT;
  END_VAR
  original := USINT#73;
  bcd_val := INT_TO_BCD(original);
  result := BCD_TO_INT(bcd_val);
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &CompilerOptions::default());

    let result = snapshot.read_as::<u8>("result");
    assert_eq!(result, 73, "expected 73, got {result}");
}

/// The default options with the two BCD policies.
fn options(invalid_digit: BcdInvalidDigit, overflow: BcdOverflow) -> CompilerOptions {
    CompilerOptions {
        policy_bcd_invalid_digit: invalid_digit,
        policy_bcd_overflow: overflow,
        ..CompilerOptions::default()
    }
}

/// A program that decodes `BYTE#16#9A`, whose low nibble is above 9.
const INVALID_DIGIT: &str = "
PROGRAM main
  VAR
    bcd_val : BYTE := 16#9A;
    result : DINT := -1;
  END_VAR
  result := BCD_TO_INT(bcd_val);
END_PROGRAM
";

/// A nibble above 9 makes the whole result 0 under `zero`, and counts at
/// its value under `digit-value`: 9 * 10 + 10.
#[rstest]
#[case::zero(BcdInvalidDigit::Zero, 0)]
#[case::digit_value(BcdInvalidDigit::DigitValue, 100)]
fn end_to_end_when_bcd_to_int_of_nibble_above_9_then_per_policy(
    #[case] invalid_digit: BcdInvalidDigit,
    #[case] expected: i32,
) {
    let snapshot = Snapshot::run(INVALID_DIGIT, &options(invalid_digit, BcdOverflow::Trap));
    assert_eq!(snapshot.read_as::<i32>("result"), expected);
}

/// A nibble above 9 traps V4008 by default, and the result is not stored.
#[test]
fn end_to_end_when_bcd_to_int_of_nibble_above_9_and_default_options_then_v4008() {
    let (snapshot, fault) = Snapshot::try_run(INVALID_DIGIT, &CompilerOptions::default());
    let trap = fault.expect("a trap").trap;
    assert_eq!(trap.v_code(), "V4008");
    assert_eq!(
        trap.to_string(),
        "BYTE#16#9A is not BCD: a digit is above 9"
    );
    assert_eq!(snapshot.read_as::<i32>("result"), -1);
}

/// A program that encodes `{int_ty}#{dec}` as a `{bit_ty}`.
fn int_to_bcd_source(int_ty: &str, bit_ty: &str, dec: &str) -> String {
    format!(
        "
PROGRAM main
  VAR
    int_val : {int_ty} := {dec};
    result : {bit_ty};
  END_VAR
  result := INT_TO_BCD(int_val);
END_PROGRAM
"
    )
}

/// A value with more digits than its bit string holds keeps its low digits
/// under `low-digits`. A negative value is its bits of its width read as
/// unsigned, so it always has too many digits.
#[rstest]
#[case::usint("USINT", "BYTE", "123", 0x23)]
#[case::sint_minus_one("SINT", "BYTE", "-1", 0x55)]
#[case::int_minus_one("INT", "WORD", "-1", 0x5535)]
#[case::udint("UDINT", "DWORD", "123456789", 0x2345_6789)]
#[case::dint_minus_one("DINT", "DWORD", "-1", 0x9496_7295)]
#[case::lint_minus_one("LINT", "LWORD", "-1", 0x6744_0737_0955_1615)]
fn end_to_end_when_int_to_bcd_of_too_many_digits_and_low_digits_then_low_digits(
    #[case] int_ty: &str,
    #[case] bit_ty: &str,
    #[case] dec: &str,
    #[case] expected: u64,
) {
    let source = int_to_bcd_source(int_ty, bit_ty, dec);
    let snapshot = Snapshot::run(
        &source,
        &options(BcdInvalidDigit::Trap, BcdOverflow::LowDigits),
    );
    assert_eq!(snapshot.read_as::<u64>("result"), expected);
}

/// A value with more digits than its bit string holds traps V4009 by
/// default, naming the value as the conversion read it.
#[rstest]
#[case::usint("USINT", "BYTE", "100", "100 does not fit in 2 BCD digits (BYTE)")]
#[case::sint_minus_one("SINT", "BYTE", "-1", "255 does not fit in 2 BCD digits (BYTE)")]
#[case::uint("UINT", "WORD", "10000", "10000 does not fit in 4 BCD digits (WORD)")]
#[case::lint_minus_one(
    "LINT",
    "LWORD",
    "-1",
    "18446744073709551615 does not fit in 16 BCD digits (LWORD)"
)]
fn end_to_end_when_int_to_bcd_of_too_many_digits_and_default_options_then_v4009(
    #[case] int_ty: &str,
    #[case] bit_ty: &str,
    #[case] dec: &str,
    #[case] message: &str,
) {
    let source = int_to_bcd_source(int_ty, bit_ty, dec);
    let (_, fault) = Snapshot::try_run(&source, &CompilerOptions::default());
    let trap = fault.expect("a trap").trap;
    assert_eq!(trap.v_code(), "V4009");
    assert_eq!(trap.to_string(), message);
}

/// The largest value each bit string holds encodes under the default
/// `trap`, so the default traps only on a value that does not fit.
#[rstest]
#[case::usint("USINT", "BYTE", "99", 0x99)]
#[case::uint("UINT", "WORD", "9999", 0x9999)]
#[case::udint("UDINT", "DWORD", "99999999", 0x9999_9999)]
#[case::ulint("ULINT", "LWORD", "9999999999999999", 0x9999_9999_9999_9999)]
fn end_to_end_when_int_to_bcd_of_largest_that_fits_and_default_options_then_digits(
    #[case] int_ty: &str,
    #[case] bit_ty: &str,
    #[case] dec: &str,
    #[case] expected: u64,
) {
    let source = int_to_bcd_source(int_ty, bit_ty, dec);
    let snapshot = Snapshot::run(&source, &CompilerOptions::default());
    assert_eq!(snapshot.read_as::<u64>("result"), expected);
}

/// The examples of IEC 61131-3:2003 Table 22 footnote d, and the values of
/// the conformance suite's `ops/bcd_conversions`: a typed decode reads one
/// decimal digit from each nibble of its bit string, and a typed encode
/// writes one decimal digit to each.
#[rstest]
#[case::footnote_d_encode("USINT_TO_BCD_BYTE(USINT#25)", "BYTE", 0x25)]
#[case::footnote_d_decode("WORD_BCD_TO_UINT(2#0011_0110_1001)", "UINT", 369)]
#[case::word_encode("UINT_TO_BCD_WORD(UINT#1234)", "WORD", 0x1234)]
#[case::word_decode("WORD_BCD_TO_UINT(WORD#16#1234)", "UINT", 1234)]
#[case::word_decode_largest("WORD_BCD_TO_UINT(WORD#16#9999)", "UINT", 9999)]
#[case::word_round_trip("WORD_BCD_TO_UINT(UINT_TO_BCD_WORD(UINT#7))", "UINT", 7)]
#[case::dword_encode("UDINT_TO_BCD_DWORD(UDINT#12345678)", "DWORD", 0x1234_5678)]
#[case::lword_decode(
    "LWORD_BCD_TO_ULINT(LWORD#16#9999_9999_9999_9999)",
    "ULINT",
    9_999_999_999_999_999
)]
#[case::byte_to_ulint("BYTE_BCD_TO_ULINT(BYTE#16#42)", "ULINT", 42)]
#[case::usint_to_lword("USINT_TO_BCD_LWORD(USINT#99)", "LWORD", 0x99)]
// A decoded value its integer does not hold keeps the low bits, as
// `LWORD_TO_USINT` does: 300 is 44 in 8 bits.
#[case::lword_to_usint_narrowed("LWORD_BCD_TO_USINT(LWORD#16#300)", "USINT", 44)]
fn end_to_end_when_typed_bcd_conversion_then_one_digit_per_nibble(
    #[case] call: &str,
    #[case] result_ty: &str,
    #[case] expected: u64,
) {
    let source = format!(
        "PROGRAM main VAR result : {result_ty}; END_VAR result := {call}; END_PROGRAM"
    );
    let snapshot = Snapshot::run(&source, &CompilerOptions::default());
    assert_eq!(snapshot.read_as::<u64>("result"), expected);
}

/// A typed encode encodes at the width of the bit string its name fixes, so
/// a value of a wider input with more digits than that bit string holds
/// traps V4009 by default, and keeps its low digits under `low-digits`.
#[test]
fn end_to_end_when_typed_bcd_encode_of_too_many_digits_then_per_policy() {
    let source = "
PROGRAM main
  VAR
    n : ULINT := 123;
    result : BYTE;
  END_VAR
  result := ULINT_TO_BCD_BYTE(n);
END_PROGRAM
";
    let (_, fault) = Snapshot::try_run(source, &CompilerOptions::default());
    let trap = fault.expect("a trap").trap;
    assert_eq!(trap.v_code(), "V4009");
    assert_eq!(trap.to_string(), "123 does not fit in 2 BCD digits (BYTE)");

    let snapshot = Snapshot::run(
        source,
        &options(BcdInvalidDigit::Trap, BcdOverflow::LowDigits),
    );
    assert_eq!(snapshot.read_as::<u64>("result"), 0x23);
}

/// A typed decode of a nibble above 9 follows the invalid-digit policy, as
/// `BCD_TO_INT` does: V4008 by default, 9 * 10 + 10 under `digit-value`.
#[test]
fn end_to_end_when_typed_bcd_decode_of_nibble_above_9_then_per_policy() {
    let source = "
PROGRAM main
  VAR
    bcd_val : BYTE := 16#9A;
    result : USINT;
  END_VAR
  result := BYTE_BCD_TO_USINT(bcd_val);
END_PROGRAM
";
    let (_, fault) = Snapshot::try_run(source, &CompilerOptions::default());
    assert_eq!(fault.expect("a trap").trap.v_code(), "V4008");

    let snapshot = Snapshot::run(
        source,
        &options(BcdInvalidDigit::DigitValue, BcdOverflow::Trap),
    );
    assert_eq!(snapshot.read_as::<u64>("result"), 100);
}
