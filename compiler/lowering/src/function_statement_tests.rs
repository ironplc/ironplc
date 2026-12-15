//! Tests of lowering a statement that calls a function and discards its
//! result (REQ-LOW-lowering-223).

use crate::test_support::lower;

/// Functions with a scalar result, a string result, a structure result and
/// outputs.
const FUNCTIONS: &str = "
TYPE Pair : STRUCT a : INT; b : INT; END_STRUCT; END_TYPE
FUNCTION Twice : INT
  VAR_INPUT x : INT; END_VAR
  Twice := x * 2;
END_FUNCTION
FUNCTION Greet : STRING
  VAR_INPUT name : STRING; END_VAR
  Greet := name;
END_FUNCTION
FUNCTION MakePair : Pair
  VAR_INPUT x : INT; END_VAR
  MakePair.a := x;
END_FUNCTION
FUNCTION Split : INT
  VAR_INPUT x : INT; END_VAR
  VAR_OUTPUT high : INT; END_VAR
  high := x / 10;
  Split := x MOD 10;
END_FUNCTION";

/// REQ-LOW-lowering-223: a statement that calls a user-defined function is a
/// `Call` statement, whose result nothing reads.
#[test]
fn lower_statement_when_function_called_as_statement_then_call_statement() {
    let outcome = lower(
        &format!(
            "{FUNCTIONS}
             PROGRAM main VAR x : INT; END_VAR
               Twice(x);
             END_PROGRAM"
        ),
        "main",
    );
    assert_eq!(outcome.statements, ["call pou1 (read i32s v0^.f0)"]);
}

/// REQ-LOW-lowering-223: a statement that calls a function whose result is a
/// string or a structure passes a `Ref` to a new temporary for the result,
/// and nothing copies it out.
#[test]
fn lower_statement_when_string_and_structure_results_discarded_then_ref_to_temporary() {
    let outcome = lower(
        &format!(
            "{FUNCTIONS}
             PROGRAM main VAR x : INT; END_VAR
               Greet('a');
               MakePair(x);
             END_PROGRAM"
        ),
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "call pou1 (ref v3) (literal string[1] \"a\")",
            "call pou2 (ref v6) (read i32s v0^.f0)",
        ]
    );
}

/// REQ-LOW-lowering-092, REQ-LOW-lowering-223: the outputs of a function
/// called as a statement are stored after the `Call` statement.
#[test]
fn lower_statement_when_function_with_output_called_as_statement_then_output_stored() {
    let outcome = lower(
        &format!(
            "{FUNCTIONS}
             PROGRAM main VAR x : INT; h : INT; END_VAR
               Split(x := x, high => h);
             END_PROGRAM"
        ),
        "main",
    );
    assert_eq!(
        outcome.statements,
        ["call pou1 (read i32s v0^.f0) (ref v4)\nassign v0^.f1 (read i32s v4)"]
    );
}

/// REQ-LOW-lowering-223: a statement that calls a standard function lowers
/// to no statement.
#[test]
fn lower_statement_when_standard_function_called_as_statement_then_no_statement() {
    let outcome = lower(
        "PROGRAM main VAR x : INT; END_VAR
           ABS(x);
           x := 1;
         END_PROGRAM",
        "main",
    );
    assert_eq!(outcome.statements, ["", "assign v0^.f0 (const i32s 1)"]);
}

/// REQ-LOW-lowering-223: a standard function called as a statement whose
/// argument calls a user-defined function is not lowered yet, so the call's
/// effect is not dropped.
#[test]
fn lower_statement_when_standard_function_argument_calls_function_then_not_yet() {
    let outcome = lower(
        &format!(
            "{FUNCTIONS}
             PROGRAM main VAR x : INT; END_VAR
               ABS(Twice(x));
             END_PROGRAM"
        ),
        "main",
    );
    assert_eq!(outcome.statements, ["unsupported"]);
}
