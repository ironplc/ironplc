//! An element of an array as the control variable of a `FOR` loop
//! (`FOR o[1] := ...`) renders with its subscripts, and the rendering
//! re-parses to the same loop. The parser accepts it in every dialect (the
//! analyzer gates `--allow-array-element-for-control`), so the default
//! options round-trip it.

use super::common::*;

#[test]
fn write_to_string_when_for_control_is_array_element_then_round_trips() {
    assert_round_trips(
        "
PROGRAM main
VAR
    o : ARRAY[1..2] OF DINT;
    m : ARRAY[1..2, 1..2] OF DINT;
    n : DINT;
END_VAR
    FOR o[1] := 0 TO 3 DO
        FOR m[1, 2] := 0 TO 2 BY 1 DO
            n := n + 1;
        END_FOR;
    END_FOR;
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
