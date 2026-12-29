//! Renderer tests for inputs declared `R_EDGE` or `F_EDGE`.

use super::common::*;

/// Edge inputs keep their edge, their retention and their place among the
/// block's other inputs through the round trip.
#[test]
fn write_to_string_when_edge_inputs_among_inputs_then_round_trips() {
    let rendered = assert_round_trips(
        "
FUNCTION_BLOCK fb
VAR_INPUT
    r : BOOL R_EDGE;
    v : INT;
    f : BOOL F_EDGE;
END_VAR
VAR_INPUT RETAIN
    k : BOOL R_EDGE;
END_VAR
VAR_OUTPUT
    q : BOOL;
END_VAR
    q := r AND f AND k;
END_FUNCTION_BLOCK
",
        &CompilerOptions::default(),
    );
    assert!(rendered.contains("r : BOOL R_EDGE;"), "{rendered}");
    assert!(rendered.contains("f : BOOL F_EDGE;"), "{rendered}");
    assert!(rendered.contains("k : BOOL R_EDGE;"), "{rendered}");
}
