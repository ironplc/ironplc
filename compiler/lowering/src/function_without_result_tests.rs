//! Tests of lowering a function declared without a return type
//! (REQ-LOW-lowering-226): it has no result, and a statement that calls it
//! is a `Call` statement with no result parameter.

use crate::test_support::{lower, lower_whole, pou};

const SOURCE: &str = "
FUNCTION Bump
  VAR_IN_OUT n : INT; END_VAR
  n := n + 1;
END_FUNCTION
FUNCTION Split
  VAR_INPUT x : INT; END_VAR
  VAR_OUTPUT high : INT; END_VAR
  high := x / 10;
END_FUNCTION
PROGRAM main
  VAR x : INT; h : INT; END_VAR
  Bump(n := x);
  Split(x := 47, high => h);
END_PROGRAM
CONFIGURATION config
  RESOURCE res ON PLC
    TASK t(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM inst WITH t : main;
  END_RESOURCE
END_CONFIGURATION
";

/// REQ-LOW-lowering-226: the function has no result variable, and its body
/// lowers.
#[test]
fn lower_program_when_function_without_return_type_then_no_result() {
    let program = lower_whole(SOURCE);

    for name in ["Bump", "Split"] {
        let function = pou(&program, name);
        assert_eq!(program.result(function), None, "{name}");
        assert!(program.statement(function, 0).unwrap().is_ok(), "{name}");
    }
}

/// REQ-LOW-lowering-226: a statement that calls the function is a `Call`
/// statement passing only its parameters, then the stores of its outputs.
#[test]
fn lower_statement_when_function_without_return_type_called_then_call_statement() {
    let outcome = lower(SOURCE, "main");

    assert_eq!(
        outcome.statements,
        [
            "call pou1 (ref v0^.f0)",
            "call pou2 (const i32s 47) (ref v4)\nassign v0^.f1 (read i32s v4)",
        ]
    );
}
