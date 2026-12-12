//! Rendering of function calls written with a library prefix.
//!
//! The parser reads `Lib.F(x)` as a method call; the analyzer decides when
//! it is a call of the function `F` and records the prefix on the
//! [`Function`]. These tests set the prefix themselves, as the analyzer
//! would, and check that the rendering writes the call as the source did.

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
