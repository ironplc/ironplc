//! Every elementary type name records the source text it was written as, so a
//! diagnostic about the type can underline it.

use super::common::*;
use dsl::core::Located;
use dsl::visitor::Visitor;
use std::convert::Infallible;

/// Collects the spans of every type name spelled `name`.
struct TypeNameSpans<'a> {
    name: &'a str,
    spans: Vec<SourceSpan>,
}

impl Visitor<Infallible> for TypeNameSpans<'_> {
    type Value = ();

    fn visit_type_name(&mut self, node: &TypeName) -> Result<(), Infallible> {
        if node.id.lower_case == self.name.to_lowercase() {
            self.spans.push(node.span());
        }
        Ok(())
    }
}

#[rstest]
#[case::variable("FUNCTION_BLOCK fb VAR x : INT; END_VAR END_FUNCTION_BLOCK", "INT")]
#[case::variable_with_value(
    "FUNCTION_BLOCK fb VAR x : DINT := 1; END_VAR END_FUNCTION_BLOCK",
    "DINT"
)]
#[case::structure_member("TYPE S : STRUCT x : LREAL; END_STRUCT; END_TYPE", "LREAL")]
#[case::alias("TYPE A : WORD; END_TYPE", "WORD")]
#[case::return_type("FUNCTION f : BOOL f := TRUE; END_FUNCTION", "BOOL")]
#[case::array_element(
    "FUNCTION_BLOCK fb VAR a : ARRAY[0..1] OF BYTE; END_VAR END_FUNCTION_BLOCK",
    "BYTE"
)]
fn parse_when_elementary_type_name_then_span_covers_the_name(
    #[case] source: &str,
    #[case] name: &str,
) {
    let library = parse_program(source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let mut visitor = TypeNameSpans {
        name,
        spans: Vec::new(),
    };
    visitor.walk(&library).unwrap();

    assert_eq!(visitor.spans.len(), 1, "{:?}", visitor.spans);
    let span = &visitor.spans[0];
    assert_eq!(&source[span.start..span.end], name);
}
