//! A statement that calls a function, discarding its result
//! (`--allow-function-call-statement`), round-trips. The parser reads it as a
//! function block invocation; the analyzer decides it calls a function, and
//! the analyzed library renders it as written.

use super::common::*;

const SOURCE: &str = "
FUNCTION F_T : BOOL
VAR_INPUT
    s : STRING;
END_VAR
    F_T := TRUE;
END_FUNCTION
PROGRAM main
    F_T('x');
    F_T(s := 'y');
END_PROGRAM
";

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_function_call_statement: true,
        ..CompilerOptions::default()
    }
}

#[test]
fn write_to_string_when_function_call_statement_then_round_trips() {
    assert_round_trips(SOURCE, &options());
}

#[test]
fn write_to_string_when_analyzed_function_call_statement_then_renders_statement() {
    let (library, _) = analyze_and_render_with_types(SOURCE, &options());

    let rendered = write_to_string(&library).unwrap();

    assert!(rendered.contains("F_T ( s := 'x' ) ;"), "{rendered}");
    assert!(rendered.contains("F_T ( s := 'y' ) ;"), "{rendered}");
    parse_program(&rendered, &FileId::default(), &options())
        .unwrap_or_else(|e| panic!("Rendering did not re-parse: {e:?}\n{rendered}"));
}
