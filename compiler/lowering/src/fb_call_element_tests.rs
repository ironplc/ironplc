//! Tests of lowering a call of an element of an array of function block
//! instances (`arr[i](...)`): the element is selected once, before the
//! inputs, and every part of the call acts on it (REQ-LOW-lowering-230).

use crate::test_support::lower;

/// A block with an input and an output, and a program with an array of it.
fn program(body: &str) -> String {
    format!(
        "FUNCTION_BLOCK CNT
         VAR_INPUT inc : DINT; END_VAR
         VAR_OUTPUT q : DINT; END_VAR
           q := q + inc;
         END_FUNCTION_BLOCK
         PROGRAM main
         VAR arr : ARRAY[1..3] OF CNT; grid : ARRAY[1..2, 0..1] OF CNT; i : DINT; END_VAR
           {body}
         END_PROGRAM"
    )
}

/// A constant subscript selects the same element wherever it is read, so it
/// is used as it is.
#[test]
fn lower_statement_when_constant_subscript_then_element_used_directly() {
    let outcome = lower(&program("arr[2](inc := 5);"), "main");

    assert_eq!(
        outcome.statements,
        [[
            "assign v0^.f0[(const i32s 2)].f0 (const i32s 5)",
            "fb-call v0^.f0[(const i32s 2)] pou1",
        ]
        .join("\n")]
    );
}

/// REQ-LOW-lowering-230: a subscript that is not a constant is evaluated
/// once, into a temporary, before the inputs. The output then goes to the
/// element the call ran, even though it writes the variable the subscript
/// read.
#[test]
fn lower_statement_when_variable_subscript_then_evaluated_once_before_inputs() {
    let outcome = lower(&program("arr[i](inc := i, q => i);"), "main");

    assert_eq!(
        outcome.statements,
        [[
            "assign v1 (read i32s v0^.f2)",
            "assign v0^.f0[(read i32s v1)].f0 (read i32s v0^.f2)",
            "fb-call v0^.f0[(read i32s v1)] pou1",
            "assign v0^.f2 (read i32s v0^.f0[(read i32s v1)].f1)",
        ]
        .join("\n")]
    );
}

/// Each subscript of a list is evaluated into a temporary of its own, in
/// order, and a constant one is not.
#[test]
fn lower_statement_when_two_dimensions_then_each_variable_subscript_pinned() {
    let outcome = lower(&program("grid[i + 1, 0]();"), "main");

    assert_eq!(
        outcome.statements,
        [[
            "assign v1 (add i32s (read i32s v0^.f2) (const i32s 1))",
            "fb-call v0^.f1[(read i32s v1), (const i32s 0)] pou1",
        ]
        .join("\n")]
    );
}
