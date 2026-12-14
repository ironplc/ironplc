//! An array whose element type is a subrange spelled in place
//! (`ARRAY[1..3] OF UINT(1..10)`) renders the subrange after `OF`, and the
//! rendering re-parses to the same declaration. The parser accepts it in
//! every dialect (the analyzer gates `--allow-array-subrange-element`), so
//! the default options round-trip it.

use super::common::*;

#[test]
fn write_to_string_when_array_of_inline_subrange_then_round_trips() {
    assert_round_trips(
        "
TYPE
    A : ARRAY[0..1, 0..2] OF INT(-5..5);
    S : STRUCT
        f : ARRAY[1..2] OF USINT(1..9);
    END_STRUCT;
END_TYPE
PROGRAM main
VAR
    a : ARRAY[1..3] OF UINT(1..10) := [3(4)];
    b : ARRAY[1..3] OF DINT(0..100);
END_VAR
    a[1] := 2;
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}
