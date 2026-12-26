//! End-to-end tests for a `CASE` on a `BYTE`, `WORD`, `DWORD` or `LWORD`, an
//! extension of the CODESYS and TwinCAT dialects (ADR-0084).
//!
//! The selector is compared as the unsigned integer of its width, so most
//! values here have the top bit of the width set, which a signed comparison
//! would read as negative.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::assert_run_with;

/// What a program stores when the labelled group runs.
const LABELLED: i32 = 1;

/// What a program stores when the `ELSE` group runs.
const ELSE: i32 = 2;

/// Runs a program that selects on `selector` with the one label list `label`,
/// and asserts which group ran, `LABELLED` or `ELSE`.
fn assert_group(dialect: Dialect, declarations: &str, selector: &str, label: &str, expected: i32) {
    let source = format!(
        "
TYPE
    Flags : BYTE;
END_TYPE

PROGRAM main
VAR
    {declarations}
    y : DINT;
END_VAR
    CASE {selector} OF
        {label}: y := {LABELLED};
    ELSE
        y := {ELSE};
    END_CASE;
END_PROGRAM
"
    );

    assert_run_with::<i32>(
        &source,
        &CompilerOptions::from_dialect(dialect),
        &[("y", expected)],
    );
}

#[rstest]
#[case::largest_byte("BYTE", "255", "255", LABELLED)]
#[case::largest_word("WORD", "65535", "65535", LABELLED)]
#[case::largest_dword("DWORD", "4294967295", "4294967295", LABELLED)]
#[case::largest_lword("LWORD", "18446744073709551615", "18446744073709551615", LABELLED)]
#[case::largest_lword_hex_label("LWORD", "18446744073709551615", "16#FFFFFFFFFFFFFFFF", LABELLED)]
#[case::byte_differs("BYTE", "254", "255", ELSE)]
#[case::lword_differs_in_top_bit("LWORD", "1", "16#8000000000000001", ELSE)]
#[case::lword_differs_in_low_bit("LWORD", "18446744073709551614", "16#FFFFFFFFFFFFFFFF", ELSE)]
fn end_to_end_when_case_on_bit_string_then_compares_every_bit(
    #[case] ty: &str,
    #[case] value: &str,
    #[case] label: &str,
    #[case] expected: i32,
    #[values(Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    assert_group(
        dialect,
        &format!("b : {ty} := {value};"),
        "b",
        label,
        expected,
    );
}

#[rstest]
#[case::byte("BYTE", "200", "128..255", LABELLED)]
#[case::byte_first("BYTE", "128", "128..255", LABELLED)]
#[case::byte_last("BYTE", "255", "128..255", LABELLED)]
#[case::byte_below("BYTE", "127", "128..255", ELSE)]
#[case::byte_across_signed_limit("BYTE", "200", "100..201", LABELLED)]
#[case::byte_above("BYTE", "200", "0..199", ELSE)]
#[case::word("WORD", "40000", "32768..65535", LABELLED)]
#[case::word_above("WORD", "40000", "0..32767", ELSE)]
#[case::dword("DWORD", "3000000000", "2147483648..4294967295", LABELLED)]
#[case::dword_above("DWORD", "3000000000", "0..2147483647", ELSE)]
#[case::lword_hex_bounds(
    "LWORD",
    "10000000000000000000",
    "16#8000000000000000..16#FFFFFFFFFFFFFFFF",
    LABELLED
)]
#[case::lword_above("LWORD", "10000000000000000000", "0..16#7FFFFFFFFFFFFFFF", ELSE)]
fn end_to_end_when_case_range_on_bit_string_then_compares_unsigned(
    #[case] ty: &str,
    #[case] value: &str,
    #[case] label: &str,
    #[case] expected: i32,
    #[values(Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    assert_group(
        dialect,
        &format!("b : {ty} := {value};"),
        "b",
        label,
        expected,
    );
}

#[rstest]
#[case::first("1", LABELLED)]
#[case::above_signed_range("200", LABELLED)]
#[case::in_range_of_list("251", LABELLED)]
#[case::none("2", ELSE)]
fn end_to_end_when_case_list_on_byte_then_matches_any_label(
    #[case] value: &str,
    #[case] expected: i32,
    #[values(Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    assert_group(
        dialect,
        &format!("b : BYTE := {value};"),
        "b",
        "1, 200, 250..255",
        expected,
    );
}

/// The selector is an expression, and only its type matters.
#[rstest]
#[case::alias("b : Flags := 200;", "b", "200")]
#[case::array_element("a : ARRAY [1..2] OF BYTE := [1, 200];", "a[2]", "200")]
#[case::bitwise("b : BYTE := 16#F5;", "b AND 16#0F", "5")]
#[case::partial_access("w : WORD := 16#C834;", "w.%B1", "16#C8")]
#[case::bitwise_on_literals("", "6 AND 3", "2")]
fn end_to_end_when_case_on_bit_string_expression_then_matches(
    #[case] declarations: &str,
    #[case] selector: &str,
    #[case] label: &str,
    #[values(Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    assert_group(dialect, declarations, selector, label, LABELLED);
}

#[rstest]
fn end_to_end_when_case_on_dereferenced_pointer_to_byte_then_matches(
    #[values(Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    let source = "
PROGRAM main
VAR
    b : BYTE := 200;
    p : POINTER TO BYTE;
    y : DINT;
END_VAR
    p := ADR(b);
    CASE p^ OF
        128..255: y := 1;
    ELSE
        y := 2;
    END_CASE;
END_PROGRAM
";

    assert_run_with::<i32>(
        source,
        &CompilerOptions::from_dialect(dialect),
        &[("y", LABELLED)],
    );
}

/// The flag alone is enough: it does not depend on the others the dialects
/// enable with it.
#[rstest]
#[case::variable("b : BYTE := 200;", "b", "200")]
#[case::bitwise_on_literals("", "6 AND 3", "2")]
fn end_to_end_when_case_on_bit_string_with_only_its_flag_then_matches(
    #[case] declarations: &str,
    #[case] selector: &str,
    #[case] label: &str,
) {
    let source = format!(
        "
PROGRAM main
VAR
    {declarations}
    y : DINT;
END_VAR
    CASE {selector} OF
        {label}: y := {LABELLED};
    ELSE
        y := {ELSE};
    END_CASE;
END_PROGRAM
"
    );
    let options = CompilerOptions {
        allow_bit_string_case_selector: true,
        ..CompilerOptions::default()
    };

    assert_run_with::<i32>(&source, &options, &[("y", LABELLED)]);
}
