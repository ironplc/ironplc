//! Round-tripping of an array initializer whose elements are array
//! initializers, `[[1, 2], [3, 4]]`.

use super::common::*;

#[test]
fn write_to_string_when_array_variable_has_array_values_then_round_trips() {
    assert_round_trips(
        "
TYPE
    ROW : ARRAY[0..2] OF INT;
    GRID : ARRAY[0..1] OF ROW;
END_TYPE
PROGRAM main
VAR
    a : ARRAY[0..1] OF ROW := [[10, 20, 30], [40, 50, 60]];
    b : ARRAY[0..3] OF ROW := [2([1, 2, 3]), 1(), [4]];
    c : ARRAY[0..1] OF GRID := [[[1, 2, 3], [4]], [5, 6]];
END_VAR
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}

#[test]
fn write_to_string_when_array_type_and_member_have_array_values_then_round_trips() {
    assert_round_trips(
        "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    PAIR : ARRAY[1..2] OF S;
    PAIRS : ARRAY[1..2] OF PAIR := [[(a := 1), (a := 2)], [(a := 3)]];
    H : STRUCT pairs : PAIRS; END_STRUCT;
END_TYPE
PROGRAM main
VAR
    h : H := (pairs := [1([(a := 4)])]);
END_VAR
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
