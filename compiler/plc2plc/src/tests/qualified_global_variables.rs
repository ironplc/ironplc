//! Rendering of global variables written with a library prefix.
//!
//! The parser reads `Lib.C` as the field `C` of a variable `Lib`; the
//! analyzer decides when it is the global variable `C` and records the prefix
//! on the [`NamedVariable`](dsl::textual::NamedVariable). Both are rendered as
//! the source wrote them.

use super::common::*;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// A global `LIMIT_A` and a program whose statements are `body`.
fn globals_program(body: &str) -> String {
    format!(
        "
VAR_GLOBAL CONSTANT
    LIMIT_A : DINT := 4;
END_VAR
PROGRAM main
VAR
    x : DINT;
END_VAR
{body}
END_PROGRAM
"
    )
}

#[test]
fn write_to_string_when_parsed_global_has_library_prefix_then_round_trips_with_prefix() {
    let source = globals_program("x := Lib.LIMIT_A + 1;");
    let rendered = assert_round_trips(&source, &twincat());

    assert!(rendered.contains("Lib.LIMIT_A + 1"), "{rendered}");
}

#[test]
fn write_to_string_with_types_when_analyzed_global_has_library_prefix_then_prefix_kept() {
    let source = globals_program("x := Lib.LIMIT_A + 1;");
    let (library, annotated) = analyze_and_render_with_types(&source, &twincat());

    assert!(annotated.contains("Lib.LIMIT_A"), "{annotated}");
    assert_annotated_reparses_as_plain(&library, &annotated, &twincat());
}
