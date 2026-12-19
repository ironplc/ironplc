//! A call of an element of an array of function block instances
//! (`timers[i](...)`) renders the element's variable reference before the
//! argument list, and the rendering re-parses to the same call. The parser
//! accepts it in every dialect (the analyzer gates
//! `--allow-array-element-fb-call`), so the default options round-trip it.

use super::common::*;

#[test]
fn write_to_string_when_array_element_called_then_round_trips() {
    assert_round_trips(
        "
FUNCTION_BLOCK CNT
VAR_INPUT
    inc : INT;
END_VAR
VAR_OUTPUT
    q : INT;
END_VAR
    q := q + inc;
END_FUNCTION_BLOCK
PROGRAM main
VAR
    arr : ARRAY[1..3] OF CNT;
    grid : ARRAY[1..2, 1..2] OF CNT;
    i : INT;
    total : INT;
END_VAR
    arr[i](inc := i, q => total);
    grid[1, i + 1]();
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
