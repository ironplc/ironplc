//! Array bounds written as a constant name or a constant expression
//! round-trip. The renderer writes the bound as it was parsed, not its value.

use super::common::*;

#[test]
fn write_to_string_when_array_bounds_are_expressions_then_round_trips() {
    let source = "
VAR_GLOBAL CONSTANT
    N : INT := 4;
END_VAR

PROGRAM main
VAR
    a1 : ARRAY[0..N - 1] OF INT;
    a2 : ARRAY[0..(N - 1)] OF INT;
    a3 : ARRAY[1..N] OF INT;
    a4 : ARRAY[-N..N * 2, 1..2] OF INT;
END_VAR
END_PROGRAM
";
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let rendered = assert_round_trips(source, &options);
    assert!(rendered.contains("N - 1"), "{rendered}");
}
