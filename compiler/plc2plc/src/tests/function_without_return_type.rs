//! A function declared without a return type
//! (`--allow-function-without-return-type`) renders with no `:` and no
//! type, and the rendering re-parses to the same declaration.

use super::common::*;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_function_without_return_type: true,
        allow_function_call_statement: true,
        ..CompilerOptions::default()
    }
}

#[test]
fn write_to_string_when_function_without_return_type_then_round_trips() {
    let rendered = assert_round_trips(
        "
FUNCTION F_SET
VAR_INPUT
    n : INT;
END_VAR
VAR_IN_OUT
    target : INT;
END_VAR
    target := n;
END_FUNCTION
PROGRAM main
VAR
    x : INT;
END_VAR
    F_SET(n := 1, target := x);
END_PROGRAM
",
        &options(),
    );

    // AST equality cannot tell `FUNCTION F_SET` from a rendering that
    // re-parses the same way, so pin that no `:` follows the name.
    assert!(rendered.contains("FUNCTION F_SET\n"), "{rendered}");
}

/// A function with no variables renders its body straight after the name.
#[test]
fn write_to_string_when_function_without_return_type_or_variables_then_round_trips() {
    assert_round_trips(
        "
FUNCTION F_NOTHING
    RETURN;
END_FUNCTION
",
        &options(),
    );
}
