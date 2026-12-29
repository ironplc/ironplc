//! End-to-end tests for the `Tc2_Utilities` string functions `F_LTrim`,
//! `F_RTrim`, `F_ToLCase` and `F_ToUCase`.
//!
//! Pins every test vector of the string-function section of the clean-room
//! specification (`specs/design/library-interfaces/tc2-utilities.md`)
//! through the shared `run_with_tc2_utilities` helper: activate (the bundled
//! `Tc2_System` and `Tc2_Utilities`, and the `Tc2_Standard` definition, under
//! the `twincat` profile) → analyze → codegen → VM run. Every row asserts
//! exact string equality.
//!
//! A `STRING` holds one Latin-1 byte per character (ADR-0016), and a test
//! reads it back as the character with that code point, so the byte 16#8A
//! reads as `'\u{8A}'`.

use crate::common::Value;
use crate::end_to_end_tc2_utilities::run_with_tc2_utilities;

/// Evaluates `call`, a call of one of the string functions written as
/// IronPLC source, and returns the result.
fn eval(call: &str) -> Value {
    let source = format!(
        "PROGRAM main
VAR
    s : STRING[255];
END_VAR
    s := {call};
END_PROGRAM
"
    );
    run_with_tc2_utilities(&source).read("s")
}

// The documentation's examples, verbatim.

#[test]
fn end_to_end_when_f_ltrim_documented_examples_then_leading_space_removed() {
    assert_eq!(eval("F_LTrim(' <trim ')"), "<trim ");
    assert_eq!(eval("F_LTrim(' <trim')"), "<trim");
    assert_eq!(eval("F_LTrim('<trim')"), "<trim");
    assert_eq!(eval("F_LTrim('')"), "");
}

#[test]
fn end_to_end_when_f_rtrim_documented_examples_then_trailing_space_removed() {
    assert_eq!(eval("F_RTrim(' trim> ')"), " trim>");
    assert_eq!(eval("F_RTrim('trim> ')"), "trim>");
    assert_eq!(eval("F_RTrim('trim>')"), "trim>");
    assert_eq!(eval("F_RTrim('')"), "");
}

#[test]
fn end_to_end_when_f_rtrim_of_f_ltrim_documented_example_then_both_ends_trimmed() {
    assert_eq!(eval("F_RTrim(F_LTrim(' <trim> '))"), "<trim>");
}

#[test]
fn end_to_end_when_f_tolcase_documented_example_then_lower_case() {
    assert_eq!(
        eval("F_ToLCase('TO LOWER CASE 1234567890 ÄÖÜß')"),
        "to lower case 1234567890 äöüß"
    );
}

#[test]
fn end_to_end_when_f_toucase_documented_example_then_upper_case() {
    assert_eq!(
        eval("F_ToUCase('to upper case 1234567890 äöüß')"),
        "TO UPPER CASE 1234567890 ÄÖÜß"
    );
}

// IronPLC's own vectors, for the cases the documentation does not show.

#[test]
fn end_to_end_when_run_of_spaces_then_whole_run_removed_and_inner_space_kept() {
    assert_eq!(eval("F_LTrim('   a b   ')"), "a b   ");
    assert_eq!(eval("F_RTrim('   a b   ')"), "   a b");
}

#[test]
fn end_to_end_when_only_spaces_then_empty() {
    assert_eq!(eval("F_LTrim('     ')"), "");
    assert_eq!(eval("F_RTrim('     ')"), "");
}

#[test]
fn end_to_end_when_tab_then_not_trimmed() {
    assert_eq!(eval("F_LTrim('$Ta')"), "\ta");
}

#[test]
fn end_to_end_when_carriage_return_and_line_feed_then_not_trimmed() {
    assert_eq!(eval("F_RTrim('a$R$L')"), "a\r\n");
}

#[test]
fn end_to_end_when_no_break_space_then_not_trimmed() {
    assert_eq!(eval("F_LTrim('$A0a')"), "\u{A0}a");
}

#[test]
fn end_to_end_when_named_arguments_then_vendor_parameter_name_resolves() {
    // As TcUnit calls them.
    assert_eq!(eval("F_LTrim(in := F_RTrim(in := '  name  '))"), "name");
}

#[test]
fn end_to_end_when_full_length_string_then_returned_whole() {
    let full = "x".repeat(255);
    assert_eq!(eval(&format!("F_LTrim('{full}')")), full.as_str());
    assert_eq!(eval(&format!("F_RTrim('{full}')")), full.as_str());
}

#[test]
fn end_to_end_when_code_page_1252_pairs_outside_latin_1_then_converted() {
    assert_eq!(
        eval("F_ToLCase('$8A$8C$8E$9F')"),
        "\u{9A}\u{9C}\u{9E}\u{FF}"
    );
    assert_eq!(
        eval("F_ToUCase('$9A$9C$9E$FF')"),
        "\u{8A}\u{8C}\u{8E}\u{9F}"
    );
}

#[test]
fn end_to_end_when_ends_of_each_range_then_converted_and_signs_unchanged() {
    assert_eq!(eval("F_ToLCase('ÀÖØÞ×')"), "àöøþ×");
    assert_eq!(eval("F_ToUCase('àöøþ÷')"), "ÀÖØÞ÷");
}

#[test]
fn end_to_end_when_letter_has_no_pair_then_unchanged() {
    assert_eq!(eval("F_ToUCase('ßµ$83')"), "ßµ\u{83}");
}

#[test]
fn end_to_end_when_case_conversion_of_empty_then_empty() {
    assert_eq!(eval("F_ToLCase('')"), "");
    assert_eq!(eval("F_ToUCase('')"), "");
}
