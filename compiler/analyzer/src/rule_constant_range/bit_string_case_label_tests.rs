//! Tests that a label of a `CASE` on a bit string, an extension
//! (`--allow-bit-string-case-selector`), is a value the bit string can hold:
//! one of the unsigned integer of its width.

use crate::test_helpers::{codes, rule_codes_after_conversions};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use rstest::rstest;

/// No problems.
const OK: &[Problem] = &[];
/// One label outside the selector's range.
const OVERFLOW: &[Problem] = &[Problem::ConstantOverflow];

#[rstest]
#[case::fills_byte("BYTE", "255", OK)]
#[case::above_byte("BYTE", "300", OVERFLOW)]
#[case::negative_byte("BYTE", "-1", OVERFLOW)]
#[case::subrange_fills_byte("BYTE", "0..255", OK)]
#[case::subrange_end_above_byte("BYTE", "128..256", OVERFLOW)]
#[case::fills_word("WORD", "65535", OK)]
#[case::above_word("WORD", "65536", OVERFLOW)]
#[case::fills_dword("DWORD", "4294967295", OK)]
#[case::above_dword("DWORD", "4294967296", OVERFLOW)]
#[case::fills_lword("LWORD", "18446744073709551615", OK)]
#[case::above_lword("LWORD", "18446744073709551616", OVERFLOW)]
#[case::negative_lword("LWORD", "-1", OVERFLOW)]
fn apply_when_case_label_on_bit_string_then_checked_against_its_width(
    #[case] selector_type: &str,
    #[case] label: &str,
    #[case] expected: &[Problem],
) {
    let program = format!(
        "
PROGRAM main
VAR
    x : {selector_type};
    y : DINT;
END_VAR
    CASE x OF
        {label}: y := 1;
    END_CASE;
END_PROGRAM"
    );
    let options = CompilerOptions {
        allow_bit_string_case_selector: true,
        ..CompilerOptions::default()
    };

    assert_eq!(
        rule_codes_after_conversions(super::apply, &program, &options),
        codes(expected)
    );
}
