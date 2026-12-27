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
