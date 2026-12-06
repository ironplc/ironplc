//! Round-tripping of an array initializer whose elements are structure
//! initializers, `[(a := 1), (a := 2)]`.

use super::common::*;

#[test]
fn write_to_string_when_array_variable_has_structure_values_then_round_trips() {
    assert_round_trips(
        "
TYPE
    S : STRUCT a : DINT; b : INT; END_STRUCT;
END_TYPE
PROGRAM main
VAR
    x : ARRAY[1..3] OF S := [(a := 1), (a := 2, b := 3), 1((b := 4))];
END_VAR
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}

#[test]
fn write_to_string_when_array_type_has_structure_values_then_round_trips() {
    assert_round_trips(
        "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    A : ARRAY[1..2] OF S := [(a := 1), (a := 2)];
END_TYPE
",
        &CompilerOptions::default(),
    );
}

#[test]
fn write_to_string_when_structure_value_holds_nested_values_then_round_trips() {
    assert_round_trips(
        "
TYPE
    P : STRUCT x : INT; END_STRUCT;
    S : STRUCT p : P; v : ARRAY[1..2] OF INT; END_STRUCT;
    H : STRUCT items : ARRAY[1..2] OF S := [(p := (x := 1), v := [2, 3])]; END_STRUCT;
END_TYPE
PROGRAM main
VAR
    h : H := (items := [(v := [4, 5]), (p := (x := 6))]);
END_VAR
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
