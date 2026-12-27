use super::*;
use crate::test_helpers::{analysis_codes, codes, rule_codes};
use rstest::rstest;
use spec_test_macro::spec_test;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_variable_length_arrays: true,
        allow_fb_inheritance: true,
        allow_this_pointer: true,
        ..CompilerOptions::default()
    }
}

/// Declarations that take variable-length arrays, and a program that calls
/// them with `call` in its body.
fn program(call: &str) -> String {
    format!(
        "
TYPE
    Row : ARRAY[1..2] OF INT;
    Pair : STRUCT a : INT; END_STRUCT;
    Other : STRUCT a : INT; END_STRUCT;
END_TYPE

FUNCTION One : DINT
VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR
    One := LOWER_BOUND(a, 1);
END_FUNCTION

FUNCTION Two : DINT
VAR_IN_OUT a : ARRAY[*, *] OF INT; END_VAR
    Two := UPPER_BOUND(a, 2);
END_FUNCTION

FUNCTION Pairs : DINT
VAR_IN_OUT a : ARRAY[*] OF Pair; END_VAR
    Pairs := 1;
END_FUNCTION

FUNCTION_BLOCK Block
VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR
METHOD M : DINT
VAR_IN_OUT b : ARRAY[*] OF INT; END_VAR
    M := 1;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    n : DINT;
    i : INT;
    x : ARRAY[3..5] OF INT;
    row1 : Row;
    grid : ARRAY[1..2, 0..4] OF INT;
    rs : ARRAY[1..2] OF REAL;
    ps : ARRAY[1..2] OF Pair;
    os : ARRAY[1..2] OF Other;
    f : Block;
END_VAR
    {call}
END_PROGRAM"
    )
}

#[spec_test(REQ_VLA_analyzer_020)]
#[rstest]
#[case::any_bounds("n := One(a := x);")]
#[case::named_array_type("n := One(a := row1);")]
#[case::positional("n := One(x);")]
#[case::two_dimensions("n := Two(a := grid);")]
#[case::structure_elements("n := Pairs(a := ps);")]
#[case::function_block("f(a := x);")]
#[case::method("n := f.M(b := x);")]
fn analyze_when_array_agrees_then_ok(#[case] call: &str) {
    assert_eq!(
        analysis_codes(&program(call), &options()),
        Vec::<String>::new()
    );
}

#[spec_test(REQ_VLA_analyzer_021)]
#[rstest]
#[case::element_type("n := One(a := rs);")]
#[case::fewer_dimensions("n := Two(a := x);")]
#[case::more_dimensions("n := One(a := grid);")]
#[case::not_an_array("n := One(a := i);")]
#[case::another_structure("n := Pairs(a := os);")]
#[case::function_block("f(a := rs);")]
#[case::method("n := f.M(b := rs);")]
fn apply_when_array_differs_then_p4059(#[case] call: &str) {
    assert_eq!(
        rule_codes(apply, &program(call), &options()),
        codes(&[Problem::FunctionCallInOutArgTypeMismatch])
    );
}

/// A function whose body calls `One` with its own parameter, declared as
/// `declared`.
fn forwarding(declared: &str) -> String {
    format!(
        "
FUNCTION One : DINT
VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR
    One := 1;
END_FUNCTION

FUNCTION Outer : DINT
VAR_IN_OUT b : {declared}; END_VAR
    Outer := One(a := b);
END_FUNCTION"
    )
}

#[spec_test(REQ_VLA_analyzer_022)]
fn apply_when_argument_is_variable_length_array_then_dimensions_and_elements_agree() {
    assert!(rule_codes(apply, &forwarding("ARRAY[*] OF INT"), &options()).is_empty());
    for differs in ["ARRAY[*, *] OF INT", "ARRAY[*] OF REAL"] {
        assert_eq!(
            rule_codes(apply, &forwarding(differs), &options()),
            codes(&[Problem::FunctionCallInOutArgTypeMismatch]),
            "{differs}"
        );
    }
}

/// A call through `THIS^` is checked as one through an instance is.
#[test]
fn apply_when_method_called_through_this_then_checked() {
    let source = "
FUNCTION_BLOCK Block
METHOD M : DINT
VAR_IN_OUT b : ARRAY[*] OF INT; END_VAR
    M := 1;
END_METHOD
METHOD Caller : DINT
VAR rs : ARRAY[1..2] OF REAL; END_VAR
    Caller := THIS^.M(b := rs);
END_METHOD
END_FUNCTION_BLOCK";
    assert_eq!(
        rule_codes(apply, source, &options()),
        codes(&[Problem::FunctionCallInOutArgTypeMismatch])
    );
}

/// A function with a variable-length array `a` and a fixed one `x`, whose
/// body is `body`.
fn body(body: &str) -> String {
    format!(
        "
FUNCTION F : DINT
VAR_IN_OUT a : ARRAY[*, *] OF INT; END_VAR
VAR x : ARRAY[1..2] OF INT; k : INT; END_VAR
    {body}
END_FUNCTION"
    )
}

#[spec_test(REQ_VLA_analyzer_030)]
#[rstest]
#[case::lower("F := LOWER_BOUND(a, 1);")]
#[case::upper("F := UPPER_BOUND(a, 2);")]
#[case::formal("F := UPPER_BOUND(ARR := a, DIM := 2);")]
#[case::loop_bounds("FOR F := LOWER_BOUND(a, 1) TO UPPER_BOUND(a, 1) DO k := a[F, 1]; END_FOR;")]
fn analyze_when_bound_arguments_valid_then_ok(#[case] statement: &str) {
    assert_eq!(
        analysis_codes(&body(statement), &options()),
        Vec::<String>::new()
    );
}

#[spec_test(REQ_VLA_analyzer_031)]
#[rstest]
#[case::fixed_array("F := LOWER_BOUND(x, 1);")]
#[case::not_an_array("F := LOWER_BOUND(k, 1);")]
#[case::dimension_zero("F := LOWER_BOUND(a, 0);")]
#[case::negative_dimension("F := LOWER_BOUND(a, -1);")]
#[case::dimension_past_last("F := UPPER_BOUND(a, 3);")]
#[case::dimension_not_literal("F := UPPER_BOUND(a, k);")]
fn apply_when_bound_argument_invalid_then_p4130(#[case] statement: &str) {
    assert_eq!(
        rule_codes(apply, &body(statement), &options()),
        codes(&[Problem::ArrayBoundArgumentInvalid])
    );
}

#[spec_test(REQ_VLA_analyzer_032)]
fn analyze_when_flag_off_then_bound_functions_are_not_declared() {
    let source = "
FUNCTION LOWER_BOUND : INT
VAR_INPUT i : INT; END_VAR
    LOWER_BOUND := i;
END_FUNCTION
PROGRAM main
VAR n : INT; END_VAR
    n := LOWER_BOUND(1);
    n := UPPER_BOUND(1);
END_PROGRAM";
    assert_eq!(
        analysis_codes(source, &CompilerOptions::default()),
        codes(&[Problem::FunctionCallUndeclared])
    );
}

/// `LOWER_BOUND` gives a `DINT`, which an `INT` does not take.
#[spec_test(REQ_VLA_analyzer_033)]
fn analyze_when_bound_stored_in_int_then_p4027() {
    assert_eq!(
        analysis_codes(&body("k := LOWER_BOUND(a, 1);"), &options()),
        codes(&[Problem::FunctionCallReturnTypeMismatch])
    );
}

#[spec_test(REQ_VLA_analyzer_010)]
#[rstest]
#[case::element("k := a[1, 2];", &[])]
#[case::any_constant_subscript("k := a[-100, 100000];", &[])]
#[case::too_few("k := a[1];", &[Problem::ArraySubscriptCountMismatch])]
#[case::too_many("k := a[1, 2, 3];", &[Problem::ArraySubscriptCountMismatch])]
fn analyze_when_subscripted_then_counted_and_not_bounded(
    #[case] statement: &str,
    #[case] expected: &[Problem],
) {
    assert_eq!(
        analysis_codes(&body(&format!("{statement} F := 1;")), &options()),
        codes(expected)
    );
}

#[spec_test(REQ_VLA_analyzer_011)]
fn analyze_when_element_of_another_type_assigned_then_reported() {
    let source = "
FUNCTION F : DINT
VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR
VAR s : STRING; END_VAR
    s := a[1];
    F := 1;
END_FUNCTION";
    assert_eq!(analysis_codes(source, &options()).len(), 1);
}

#[spec_test(REQ_VLA_analyzer_012)]
fn analyze_when_whole_variable_length_array_assigned_then_p2037() {
    let source = "
FUNCTION F : DINT
VAR_IN_OUT a : ARRAY[*] OF INT; b : ARRAY[*] OF INT; END_VAR
    a := b;
    F := 1;
END_FUNCTION";
    assert_eq!(
        analysis_codes(source, &options()),
        codes(&[Problem::AggregateAssignmentTypeMismatch])
    );
}
