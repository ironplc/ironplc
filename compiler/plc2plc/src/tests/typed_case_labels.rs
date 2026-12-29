//! Renderer test for an integer written with its type as a `CASE` label.

use super::common::*;

#[test]
fn write_to_string_when_typed_case_labels_then_round_trips() {
    assert_round_trips(
        "
PROGRAM main
VAR
    n : INT;
END_VAR
CASE n OF
    INT#-5, WORD#16#5: n := 1;
    INT#7..INT#9: n := 2;
END_CASE;
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
