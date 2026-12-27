//! Renderer tests for an integer written with its type: the prefix is part
//! of what the program says, so the rendering keeps it.

use super::common::*;

#[test]
fn write_to_string_when_typed_integer_literal_then_keeps_type() {
    let rendered = assert_round_trips(
        "
PROGRAM main
VAR
    r : SINT;
    s : INT := INT#-7;
END_VAR
r := INT#100;
END_PROGRAM
",
        &CompilerOptions::default(),
    );
    assert!(rendered.contains("r := INT#100"), "{rendered}");
}
