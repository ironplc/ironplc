//! Renderer test for an incomplete address on an element of a structure.

use super::common::*;

#[test]
fn write_to_string_when_structure_element_has_address_then_round_trips() {
    assert_round_trips(
        "
TYPE
    Io : STRUCT
        start AT %I* : BOOL;
        speed AT %Q* : WORD;
        count : INT;
    END_STRUCT;
END_TYPE
",
        &CompilerOptions::default(),
    );
}
