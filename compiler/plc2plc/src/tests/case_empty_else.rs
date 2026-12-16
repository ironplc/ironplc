//! Round-tripping a CASE whose ELSE body has no statement.

use super::common::*;

#[test]
fn write_to_string_when_case_else_empty_then_round_trips() {
    let source = "
FUNCTION_BLOCK FB_Example
VAR
    x : INT;
    y : INT;
END_VAR
CASE x OF
    1: y := 1;
ELSE
    (* None *)
END_CASE;
END_FUNCTION_BLOCK
";
    // The source's empty ELSE body needs `--allow-missing-semicolon`.
    let options = CompilerOptions {
        allow_missing_semicolon: true,
        ..CompilerOptions::default()
    };
    let rendered = assert_round_trips(source, &options);

    // An empty ELSE body does what no ELSE does, so the renderer leaves the
    // ELSE out and the rendering parses without the flag.
    assert!(!rendered.contains("ELSE"));
    parse_program(&rendered, &FileId::default(), &CompilerOptions::default())
        .expect("rendered CASE must parse without allow_missing_semicolon");
}
