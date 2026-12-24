//! What analysis says about a call of an element of an array of function
//! block instances (`arr[i](...)`): the element is checked as the instance
//! of a named call is, and its subscripts as those of any variable
//! reference. Whether the call is allowed at all is
//! `rule_array_element_fb_call_allowed`.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use rstest::rstest;

use crate::test_helpers::{analyze_with_tc2_standard, diagnostic_codes};

/// A block `CNT` with an `INT` input and output, and a program with arrays
/// of it, of `INT` and of `TON`, whose body is `body`.
fn source(body: &str) -> String {
    format!(
        "FUNCTION_BLOCK CNT
VAR_INPUT inc : INT; END_VAR
VAR_OUTPUT q : INT; END_VAR
q := q + inc;
END_FUNCTION_BLOCK
PROGRAM main
VAR
arr : ARRAY[1..3] OF CNT;
grid : ARRAY[1..2, 0..1] OF CNT;
timers : ARRAY[1..2] OF TON;
ints : ARRAY[1..3] OF INT;
i : INT;
u : UDINT;
b : BOOL;
total : INT;
END_VAR
{body}
END_PROGRAM"
    )
}

fn assert_codes(body: &str, expected: &[&str]) {
    let options = CompilerOptions::from_profile(Profile::TwinCat);
    let source = source(body);
    let library =
        ironplc_parser::parse_program(&source, &FileId::default(), &options).expect("parses");
    let (_, context) = analyze_with_tc2_standard(&[&library], &options).expect("analyzes");
    assert_eq!(diagnostic_codes(context.diagnostics()), expected);
}

#[rstest]
#[case::variable_subscript("arr[i](inc := i);")]
#[case::constant_subscript("arr[2](inc := 1, q => total);")]
#[case::unsigned_subscript("arr[u](inc := 1);")]
#[case::expression_subscript("arr[i + 1](inc := i);")]
#[case::two_dimensions("grid[1, i](inc := 1);")]
#[case::standard_block("timers[i](IN := b, PT := T#1S);")]
fn analyze_when_element_called_then_no_diagnostics(#[case] body: &str) {
    assert_codes(body, &[]);
}

#[rstest]
// An element that is not a function block instance is not one to call.
#[case::element_not_a_block("ints[1]();", "P4012")]
// The arguments are checked against the element's block.
#[case::unknown_input("arr[1](missing := 1);", "P4002")]
#[case::input_of_wrong_type("arr[1](inc := TRUE);", "P4026")]
// The subscripts are checked as those of any variable reference.
#[case::bool_subscript("arr[b](inc := 1);", "P4086")]
#[case::constant_subscript_out_of_range("arr[4](inc := 1);", "P2027")]
fn analyze_when_element_call_invalid_then_diagnostic(#[case] body: &str, #[case] code: &str) {
    assert_codes(body, &[code]);
}
