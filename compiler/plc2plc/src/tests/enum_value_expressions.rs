//! Round-tripping of enumerated values written `Type#value` in an
//! expression.

use super::common::*;

#[test]
fn write_to_string_when_expression_has_qualified_enumerated_values_then_round_trips() {
    assert_round_trips(
        "
TYPE COLOR : (RED, GREEN); END_TYPE

FUNCTION F : BOOL
VAR_INPUT
    c : COLOR;
END_VAR
F := c = COLOR#GREEN;
END_FUNCTION

PROGRAM main
VAR
    c : COLOR;
    b : BOOL;
END_VAR
c := COLOR#GREEN;
IF c = COLOR#RED THEN
    b := F(c := COLOR#GREEN);
END_IF;
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
