//! A `VAR_INPUT CONSTANT` block (`--allow-input-constant`) of a function,
//! function block, method or program round-trips with its qualifier. The
//! flag gates the block in the analyzer, so the parser reads it with or
//! without the flag.

use super::common::*;

#[test]
fn write_to_string_when_input_constant_blocks_then_round_trips() {
    let source = "
FUNCTION F : INT
VAR_INPUT CONSTANT
    x : INT;
    s : STRING[16] := 'abc';
END_VAR
VAR_INPUT
    y : INT;
END_VAR
    F := x;
END_FUNCTION

FUNCTION_BLOCK FB_A
VAR_INPUT CONSTANT
    c : INT := 2;
END_VAR
METHOD M : INT
VAR_INPUT CONSTANT
    m : INT;
END_VAR
    M := m + c;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR_INPUT CONSTANT
    p : INT;
END_VAR
END_PROGRAM
";
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };

    let rendered = assert_round_trips(source, &options);

    // The renderer writes one block for each variable.
    assert_eq!(
        rendered.matches("VAR_INPUT CONSTANT").count(),
        5,
        "{rendered}"
    );
    assert_eq!(rendered.matches("VAR_INPUT\n").count(), 1, "{rendered}");
}
