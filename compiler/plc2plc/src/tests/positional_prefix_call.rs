//! Round-tripping of calls that pass their first inputs by position and the
//! rest by name, as CODESYS and TwinCAT allow.
//!
//! The renderer writes a call's arguments as the parser read them, so the
//! rendered text keeps the positional inputs first.

use super::common::*;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

#[test]
fn write_to_string_when_positional_prefix_call_then_arguments_kept_in_order() {
    let source = "
FUNCTION F : LREAL
VAR_INPUT a : LREAL; P : LREAL := 1.0; END_VAR
VAR_OUTPUT clamped : BOOL; END_VAR
F := a;
END_FUNCTION

FUNCTION_BLOCK FB
VAR_INPUT a : INT; b : INT; END_VAR
METHOD M : INT
VAR_INPUT x : INT; z : INT; END_VAR
M := x + z;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR r : LREAL; c : BOOL; i : FB; n : INT; END_VAR
r := F(1.0, P := 2.0, clamped => c);
i(1, b := 2);
n := i.M(1, z := 2);
END_PROGRAM
";
    let rendered = assert_round_trips(source, &twincat());

    assert!(
        rendered.contains("F ( 1.0 , P := 2.0 , clamped => c )"),
        "{rendered}"
    );
    assert!(rendered.contains("i ( 1 , b := 2 )"), "{rendered}");
    assert!(rendered.contains("M ( 1 , z := 2 )"), "{rendered}");
}
