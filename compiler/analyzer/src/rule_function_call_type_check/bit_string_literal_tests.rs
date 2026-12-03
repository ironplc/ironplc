//! Tests for an untyped integer where a bit string is expected: an unsigned
//! integer literal stands for a `BYTE`, `WORD`, `DWORD` or `LWORD` value in
//! every dialect, as IEC 61131-3 defines it, while an integer whose width its
//! context picks, such as `TRUNC(r)`, does so only with
//! `--allow-untyped-int-to-bit-string` (ADR-0067). A bitwise operation on
//! literals is a bit string, and not an integer, without that flag.

use crate::test_helpers::rule_codes;
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use rstest::rstest;
use spec_test_macro::spec_test;

/// `body` inside a program declaring one variable of each type it uses.
fn program(body: &str) -> String {
    format!(
        "PROGRAM main
         VAR ob : BYTE; w : WORD; i : INT; x : BOOL; r : REAL; n : INT; END_VAR
         {body}
         END_PROGRAM"
    )
}

fn with_untyped_int_flag() -> CompilerOptions {
    CompilerOptions {
        allow_untyped_int_to_bit_string: true,
        ..CompilerOptions::default()
    }
}

#[spec_test(REQ_ETR_analyzer_016)]
#[rstest]
#[case::hexadecimal("ob := 16#A5;")]
#[case::decimal("ob := 165;")]
#[case::binary("w := 2#1000_0000_0000_0001;")]
#[case::octal("ob := 8#17;")]
#[case::bitwise_of_literals("ob := 16#0F AND 16#F0;")]
#[case::not_of_literal("ob := NOT 16#0F;")]
#[case::shift_argument("w := SHL(16#0001, n);")]
#[case::selection_of_literals("ob := MAX(16#0F, 16#F0);")]
fn apply_when_untyped_literal_where_bit_string_expected_then_ok(#[case] body: &str) {
    assert!(rule_codes(super::apply, &program(body), &CompilerOptions::default()).is_empty());
}

#[spec_test(REQ_ETR_analyzer_016)]
#[rstest]
#[case::trunc("w := TRUNC(r);", Problem::FunctionCallReturnTypeMismatch)]
#[case::arithmetic_of_literals("ob := 16#0F + 1;", Problem::AssignmentTypeMismatch)]
#[case::abs_of_literal("w := ABS(5);", Problem::AssignmentTypeMismatch)]
#[case::shift_argument("w := SHL(TRUNC(r), n);", Problem::FunctionCallArgTypeMismatch)]
fn apply_when_untyped_int_where_bit_string_expected_then_mismatch(
    #[case] body: &str,
    #[case] problem: Problem,
) {
    assert_eq!(
        rule_codes(super::apply, &program(body), &CompilerOptions::default()),
        vec![problem.code()]
    );
}

#[spec_test(REQ_ETR_analyzer_016)]
#[rstest]
#[case::trunc("w := TRUNC(r);")]
#[case::arithmetic_of_literals("ob := 16#0F + 1;")]
#[case::abs_of_literal("w := ABS(5);")]
#[case::shift_argument("w := SHL(TRUNC(r), n);")]
#[case::bitwise_of_literals_into_integer("i := 16#0F AND 16#F0;")]
fn apply_when_untyped_int_where_bit_string_expected_with_flag_then_ok(#[case] body: &str) {
    assert!(rule_codes(super::apply, &program(body), &with_untyped_int_flag()).is_empty());
}

#[spec_test(REQ_ETR_analyzer_016)]
#[rstest]
#[case::integer_target("i := 16#0F AND 16#F0;")]
#[case::bool_target("x := 16#0F AND 16#F0;")]
#[case::not_into_integer("i := NOT 16#0F;")]
fn apply_when_bitwise_of_literals_into_integer_or_bool_then_assignment_type_mismatch(
    #[case] body: &str,
) {
    assert_eq!(
        rule_codes(super::apply, &program(body), &CompilerOptions::default()),
        vec![Problem::AssignmentTypeMismatch.code()]
    );
}
