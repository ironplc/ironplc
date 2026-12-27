//! End-to-end tests for numeric ↔ STRING type conversions.

use ironplc_parser::options::{CompilerOptions, Profile};
use rstest::rstest;

use crate::common::Snapshot;

// =========================================================================
// <TYPE>_TO_STRING
//
// Integer decimal formatting stays a parametrized table (not a property test)
// so REAL_TO_STRING, whose decimal formatting has no clean Rust oracle, can
// share the identical scaffold. Each case is (declared type, initial value,
// expected decimal string).
// =========================================================================

#[rstest]
#[case::int_positive("INT", "42", "42")]
#[case::int_negative("INT", "-123", "-123")]
#[case::int_zero("INT", "0", "0")]
#[case::dint_large("DINT", "2147483647", "2147483647")]
#[case::dint_negative("DINT", "-100", "-100")]
#[case::sint_negative("SINT", "-7", "-7")]
#[case::usint("USINT", "255", "255")]
#[case::uint("UINT", "65535", "65535")]
#[case::udint_large("UDINT", "4294967295", "4294967295")]
#[case::dword("DWORD", "255", "255")]
#[case::word("WORD", "1000", "1000")]
#[case::byte("BYTE", "42", "42")]
// Rust formats 3.5_f32 as "3.5", -0.5 as "-0.5", and 100.0 as "100".
#[case::real_positive("REAL", "3.5", "3.5")]
#[case::real_negative("REAL", "-0.5", "-0.5")]
#[case::real_integer_value("REAL", "100.0", "100")]
#[case::lint_min("LINT", "-9223372036854775808", "-9223372036854775808")]
#[case::lint_max("LINT", "9223372036854775807", "9223372036854775807")]
#[case::ulint_max("ULINT", "18446744073709551615", "18446744073709551615")]
#[case::lword_max("LWORD", "16#FFFFFFFFFFFFFFFF", "18446744073709551615")]
#[case::lword("LWORD", "42", "42")]
// LREAL formats as REAL does: the shortest decimal that reads back as it.
#[case::lreal_positive("LREAL", "3.5", "3.5")]
#[case::lreal_negative("LREAL", "-0.25", "-0.25")]
#[case::lreal_integer_value("LREAL", "100.0", "100")]
#[case::lreal_precise("LREAL", "0.1", "0.1")]
#[case::lreal_seventeen_digits("LREAL", "1.2345678901234567", "1.2345678901234567")]
fn num_to_string(#[case] ty: &str, #[case] value: &str, #[case] expected: &str) {
    let source = format!(
        "
PROGRAM main
  VAR
    x : {ty} := {value};
    s : STRING;
  END_VAR
  s := {ty}_TO_STRING(x);
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &CompilerOptions::default());
    assert_eq!(snapshot.read("s"), expected);
}

/// REQ-LOW-codegen-233: a conversion to a `STRING` writes the whole text of
/// its number and cuts it only at the default capacity: an `LREAL` of 1e300,
/// whose text is 301 digits, gives its first 254 by default and its first 80
/// under the `twincat` profile, whose default string length is 80.
#[rstest]
#[case::default(CompilerOptions::default(), 254)]
#[case::twincat(CompilerOptions::from_profile(Profile::TwinCat), 80)]
fn lreal_to_string_when_text_longer_than_default_capacity_then_cut_at_capacity(
    #[case] options: CompilerOptions,
    #[case] capacity: usize,
) {
    let source = "
PROGRAM main
  VAR
    x : LREAL := 1.0E300;
    s : STRING;
  END_VAR
  s := LREAL_TO_STRING(x);
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options);
    let expected = format!("1{}", "0".repeat(capacity - 1));
    assert_eq!(snapshot.read("s"), expected.as_str());
}

// =========================================================================
// STRING_TO_<INTEGER>
//
// The integer targets honor the string-to-number behavior policies; their
// bounds, the invalid inputs and every policy combination are covered in
// `end_to_end_string_to_int` and `end_to_end_string_to_udint`. This is the
// round trip through the string form.
// =========================================================================

#[rstest]
#[case::int_valid("INT", "123", 123)]
#[case::int_negative("INT", "-456", -456)]
#[case::dint_large("DINT", "2147483647", 2147483647)]
fn string_to_int(#[case] tgt: &str, #[case] input: &str, #[case] expected: i32) {
    let source = format!(
        "
PROGRAM main
  VAR
    s : STRING := '{input}';
    x : {tgt};
  END_VAR
  x := STRING_TO_{tgt}(s);
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &CompilerOptions::default());
    assert_eq!(snapshot.read_as::<i32>("x"), expected);
}

// =========================================================================
// STRING_TO_REAL
//
// The real targets honor the string-to-number behavior policies; their
// grammar, the overflow and NaN rules, and every policy combination are
// covered in `end_to_end_string_to_real`. This is the plain conversion.
// =========================================================================

e2e_f32_near!(
    string_to_real_when_valid_then_parsed,
    1e-5,
    "
PROGRAM main
  VAR
    s : STRING := '2.5';
    x : REAL;
  END_VAR
  x := STRING_TO_REAL(s);
END_PROGRAM
",
    &[("x", 2.5)],
);

#[test]
fn conversion_result_when_used_as_a_string_operand_then_narrow_encoding() {
    // A conversion builds a Latin-1 string, and nothing in the call spells
    // that out: it is neither a literal nor a declared variable, and neither
    // of the two encodings a string function preserves. The return type the
    // analyzer gave the call is what says so.
    let source = "
PROGRAM main
  VAR
    i : INT := 42;
    out : STRING[20];
  END_VAR
  out := CONCAT(INT_TO_STRING(i), 'x');
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &CompilerOptions::default());

    // `out` is the first string in the data region; CONCAT's temporaries
    // follow it.
    assert_eq!(snapshot.read("out"), "42x");
}
