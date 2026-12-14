//! Renderer tests for `EN` and `ENO`, names like any other: declared as a
//! function block's input and output, and named as call arguments.

use super::common::*;

#[test]
fn write_to_string_when_en_and_eno_declared_and_named_in_calls_then_round_trips() {
    assert_round_trips(
        "
FUNCTION_BLOCK COUNT
VAR_INPUT
    EN : BOOL := TRUE;
    inc : INT;
END_VAR
VAR_OUTPUT
    ENO : BOOL;
    total : INT;
END_VAR
    total := total + inc;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    c : COUNT;
    run_it : BOOL;
    done : BOOL;
    r : INT;
END_VAR
    c(EN := run_it, inc := 5, ENO => done);
    r := LIMIT(EN := run_it, IN := r, MX := 5, ENO => done);
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
