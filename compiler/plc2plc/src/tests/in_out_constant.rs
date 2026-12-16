//! A `VAR_IN_OUT CONSTANT` block (`--allow-in-out-constant`) of a function,
//! function block, method or program round-trips with its qualifier. The
//! flag gates the block in the analyzer, so the parser reads it with or
//! without the flag.

use super::common::*;

#[test]
fn write_to_string_when_in_out_constant_blocks_then_round_trips() {
    let source = "
FUNCTION F : INT
VAR_IN_OUT CONSTANT
    x : INT;
    s : STRING[16];
END_VAR
VAR_IN_OUT
    y : INT;
END_VAR
    F := x;
END_FUNCTION

FUNCTION_BLOCK FB_A
VAR_IN_OUT CONSTANT
    c : INT;
END_VAR
METHOD M : INT
VAR_IN_OUT CONSTANT
    m : INT;
END_VAR
    M := m + c;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR_IN_OUT CONSTANT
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
        rendered.matches("VAR_IN_OUT CONSTANT").count(),
        5,
        "{rendered}"
    );
    assert_eq!(rendered.matches("VAR_IN_OUT\n").count(), 1, "{rendered}");
}
