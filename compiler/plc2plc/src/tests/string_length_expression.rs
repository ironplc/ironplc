//! Renderer test for a constant expression as the length of a string.

use super::common::*;

#[test]
fn write_to_string_when_string_length_is_expression_then_round_trips() {
    assert_round_trips(
        "
TYPE
    Name : STRING[N * 2];
END_TYPE
PROGRAM main
VAR
    a : STRING[N * 2] := 'a';
    b : WSTRING[20 - N];
    c : ARRAY[1..2] OF STRING[(N + 1) * 2];
END_VAR
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
