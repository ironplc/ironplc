//! Round-tripping of calls that name their first inputs and pass the rest by
//! position, as TwinCAT allows.
//!
//! The renderer writes a call's arguments as the parser read them, so the
//! rendered text keeps the named inputs first.

use super::common::*;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

#[test]
fn write_to_string_when_positional_after_named_call_then_arguments_kept_in_order() {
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
r := F(a := 1.0, 2.0, clamped => c);
i(a := 1, 2);
n := i.M(x := 1, 2);
END_PROGRAM
";
    let rendered = assert_round_trips(source, &twincat());

    assert!(
        rendered.contains("F ( a := 1.0 , 2.0 , clamped => c )"),
        "{rendered}"
    );
    assert!(rendered.contains("i ( a := 1 , 2 )"), "{rendered}");
    assert!(rendered.contains("M ( x := 1 , 2 )"), "{rendered}");
}
