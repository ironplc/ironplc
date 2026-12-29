//! A subrange bound and a string length may each be the name of a constant
//! rather than a literal (`INT(0..MaxValue)`, `STRING[MaxLen]`). Each
//! renders as the name and the rendering re-parses to the same declaration.
//! The parser accepts a name in every dialect (the analyzer gates
//! `--allow-constant-type-params`), so the default options round-trip it.
//! Array dimensions written as names or expressions are
//! `array_bound_expressions.rs`'s.

use super::common::*;

#[test]
fn write_to_string_when_subrange_bounds_are_constants_then_round_trips() {
    assert_round_trips(
        "
TYPE
    Percent : INT(MinValue..MaxValue);
    Grid : ARRAY[0..1, 0..2] OF UINT(1..MaxValue);
    S : STRUCT
        f : ARRAY[1..2] OF INT(MinValue..100);
        g : INT(-5..MaxValue);
    END_STRUCT;
END_TYPE
PROGRAM main
VAR
    a : ARRAY[1..3] OF UINT(1..MaxValue);
    n : UINT(0..MaxValue);
END_VAR
    a[1] := 2;
END_PROGRAM
",
        &CompilerOptions::default(),
    );
}

#[test]
fn write_to_string_when_string_lengths_are_constants_then_round_trips() {
    assert_round_trips(
        "
TYPE
    Name : STRING[MaxLen];
    Names : ARRAY[1..3] OF WSTRING[MaxLen];
END_TYPE
FUNCTION F : STRING[MaxLen]
VAR_INPUT
    s : STRING[MaxLen];
END_VAR
    F := s;
END_FUNCTION
",
        &CompilerOptions::default(),
    );
}
