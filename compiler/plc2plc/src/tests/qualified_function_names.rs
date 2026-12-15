//! Rendering of function calls written with a library prefix.
//!
//! The parser reads `Lib.F(x)` as a method call, and the statement
//! `Lib.F(x);` as a method call statement; the analyzer decides when
//! it is a call of the function `F` and records the prefix on the
//! [`Function`]. Both are rendered as the source wrote them. A prefix takes
//! no part in AST equality (a library's names are flat), so the tests check
//! the rendered text as well.

use std::convert::Infallible;

use dsl::common::Library;
use dsl::core::Id;
use dsl::fold::Fold;
use dsl::textual::Function;

use super::common::*;

/// Records the library prefix `qualifier` on every function call.
struct Qualify(&'static str);

impl Fold<Infallible> for Qualify {
    fn fold_function(&mut self, node: Function) -> Result<Function, Infallible> {
        let mut node = node.recurse_fold(self)?;
        node.qualifier = Some(Id::from(self.0));
        Ok(node)
    }
}

fn render_qualified(body: &str, qualifier: &'static str) -> String {
    let source = format!(
        "
PROGRAM main
VAR
    x : LREAL;
END_VAR
{body}
END_PROGRAM
"
    );
    let library: Library = parse_program(&source, &FileId::default(), &CompilerOptions::default())
        .unwrap_or_else(|e| panic!("Source did not parse: {e:?}\n{source}"));
    let library = Qualify(qualifier).fold_library(library).unwrap();
    write_to_string(&library).unwrap()
}

#[test]
fn write_to_string_when_function_has_library_prefix_then_prefix_written_before_name() {
    let rendered = render_qualified("x := LTRUNC(2.5);", "Tc2_Math");

    assert!(
        rendered.contains("x := Tc2_Math.LTRUNC ( 2.5 )"),
        "{rendered}"
    );
}

#[test]
fn write_to_string_when_prefixed_function_is_an_argument_then_both_prefixes_written() {
    let rendered = render_qualified("x := MAX(LTRUNC(2.5), 1.0);", "Lib");

    assert!(
        rendered.contains("Lib.MAX ( Lib.LTRUNC ( 2.5 )"),
        "{rendered}"
    );
}

#[test]
fn write_to_string_when_function_has_no_library_prefix_then_name_alone_written() {
    let source = "
PROGRAM main
VAR
    x : LREAL;
END_VAR
x := LTRUNC(2.5);
END_PROGRAM
";
    let rendered = assert_round_trips(source, &CompilerOptions::default());

    assert!(rendered.contains("x := LTRUNC ("), "{rendered}");
}

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// A function `F2` of two inputs and a program whose statements are `body`.
fn calls_program(body: &str) -> String {
    format!(
        "
FUNCTION F2 : LREAL
VAR_INPUT a : LREAL; b : LREAL; END_VAR
F2 := a + b;
END_FUNCTION
PROGRAM main
VAR
    x : LREAL;
END_VAR
{body}
END_PROGRAM
"
    )
}

#[test]
fn write_to_string_when_parsed_call_has_library_prefix_then_round_trips_with_prefix() {
    let source = calls_program(
        "x := Tc2_Math.LTRUNC(2.5);
x := F2(a := Tc2_Math.LTRUNC(2.5), b := 1.0);
x := F2(Tc2_Math.LTRUNC(2.5), 1.0);",
    );
    let rendered = assert_round_trips(&source, &twincat());

    // Before analysis the call is a method call, which the renderer writes
    // with a space after the period; it re-parses the same.
    assert_eq!(rendered.matches("Tc2_Math.").count(), 3, "{rendered}");
}

#[test]
fn write_to_string_with_types_when_analyzed_call_has_library_prefix_then_prefix_kept() {
    let source = calls_program("x := F2(a := Lib.F2(1.0, 2.0), b := 1.0);");
    let (library, annotated) = analyze_and_render_with_types(&source, &twincat());

    assert!(annotated.contains("Lib.F2 ("), "{annotated}");
    assert_annotated_reparses_as_plain(&library, &annotated, &twincat());
}

#[test]
fn write_to_string_when_parsed_call_statement_has_library_prefix_then_round_trips_with_prefix() {
    let source = calls_program(
        "Tc2_Math.LTRUNC(2.5);
Lib.F2(a := Tc2_Math.LTRUNC(2.5), b := 1.0);",
    );
    let rendered = assert_round_trips(&source, &twincat());

    // Before analysis the statement is a method call statement.
    assert_eq!(rendered.matches("Tc2_Math.").count(), 2, "{rendered}");
    assert_eq!(rendered.matches("Lib.").count(), 1, "{rendered}");
}

#[test]
fn write_to_string_when_analyzed_call_statement_has_library_prefix_then_renders_prefixed_statement()
{
    let source = calls_program("Lib.F2(a := 1.0, b := Lib.F2(1.0, 2.0));");
    let (library, annotated) = analyze_and_render_with_types(&source, &twincat());

    let rendered = write_to_string(&library).unwrap();

    // After analysis the statement calls the function, which the renderer
    // writes with the prefix the source wrote, as text the parser accepts.
    assert!(
        rendered.contains("Lib.F2 ( a := 1.0 , b := Lib.F2 ( a := 1.0 , b := 2.0 ) ) ;"),
        "{rendered}"
    );
    assert_annotated_reparses_as_plain(&library, &annotated, &twincat());
}
