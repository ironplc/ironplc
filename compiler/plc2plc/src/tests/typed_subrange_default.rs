//! Renderer test for an integer written with its type as a subrange's default.

use super::common::*;

#[test]
fn write_to_string_when_typed_subrange_default_then_round_trips() {
    assert_round_trips(
        "
TYPE
    Peak : ULINT(1..5) := ULINT#3;
END_TYPE
PROGRAM main
VAR
    m : INT(1..5) := INT#3;
END_VAR
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
