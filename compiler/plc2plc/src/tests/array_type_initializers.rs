//! Round-tripping of the initial values written in an array type
//! declaration, `TYPE A3 : ARRAY[1..3] OF DINT := [4, 5, 6]; END_TYPE`.

use super::common::*;

#[test]
fn write_to_string_when_array_type_declaration_has_values_then_round_trips() {
    assert_round_trips(
        "
TYPE
    A3 : ARRAY[1..3] OF DINT := [4, 5, 6];
END_TYPE
",
        &CompilerOptions::default(),
    );
}

#[test]
fn write_to_string_when_array_type_declaration_has_repeated_values_then_round_trips() {
    assert_round_trips(
        "
TYPE
    A5 : ARRAY[1..5] OF INT := [2(0), 3(7)];
END_TYPE
",
        &CompilerOptions::default(),
    );
}

#[test]
fn write_to_string_when_array_type_declaration_has_enumerated_values_then_round_trips() {
    assert_round_trips(
        "
TYPE
    Color : (Red, Green);
    Colors : ARRAY[1..2] OF Color := [Green, Red];
END_TYPE
",
        &CompilerOptions::default(),
    );
}

#[test]
fn write_to_string_when_multidimensional_array_type_declaration_has_values_then_round_trips() {
    assert_round_trips(
        "
TYPE
    Grid : ARRAY[0..1, 0..1] OF DINT := [1, 2, 3, 4];
END_TYPE
",
        &CompilerOptions::default(),
    );
}
