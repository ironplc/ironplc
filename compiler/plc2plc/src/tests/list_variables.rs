//! Rendering of a variable reached through a named global variable list's
//! name (`GVL.nCount`).
//!
//! The parser reads `GVL.nCount` as a field of a variable; the analyzer
//! decides when the name before the period is a list and records the
//! reference as a [`ListVariable`]. It is rendered as the source wrote it,
//! so the text re-parses to what the parser first read.

use std::convert::Infallible;

use dsl::common::Library;
use dsl::fold::Fold;
use dsl::textual::{
    InstancePath, ListVariable, NamedVariable, PathHead, PathStep, StructuredVariable,
    SymbolicVariableKind,
};

use super::common::*;

/// Records every field of a variable named `GVL`, and every call path that
/// starts at one, as a variable of the list `GVL`, as the analyzer does.
struct InList;

impl Fold<Infallible> for InList {
    fn fold_symbolic_variable_kind(
        &mut self,
        node: SymbolicVariableKind,
    ) -> Result<SymbolicVariableKind, Infallible> {
        if let SymbolicVariableKind::Structured(StructuredVariable { record, field }) = &node {
            if let SymbolicVariableKind::Named(NamedVariable { name }) = record.as_ref() {
                if name.original() == "GVL" {
                    return Ok(SymbolicVariableKind::InList(Box::new(ListVariable {
                        list: name.clone(),
                        name: field.clone(),
                    })));
                }
            }
        }
        node.recurse_fold(self)
    }

    fn fold_instance_path(&mut self, node: InstancePath) -> Result<InstancePath, Infallible> {
        match (&node.head, node.steps.split_first()) {
            (PathHead::Named(list), Some((PathStep::Field(name), rest)))
                if list.original() == "GVL" =>
            {
                Ok(InstancePath {
                    head: PathHead::InList(Box::new(ListVariable {
                        list: list.clone(),
                        name: name.clone(),
                    })),
                    steps: rest.to_vec(),
                })
            }
            _ => node.recurse_fold(self),
        }
    }
}

fn parse(body: &str) -> Library {
    let source = format!(
        "
PROGRAM main
VAR
    r : INT;
END_VAR
{body}
END_PROGRAM
"
    );
    parse_program(&source, &FileId::default(), &CompilerOptions::default())
        .unwrap_or_else(|e| panic!("Source did not parse: {e:?}\n{source}"))
}

/// Renders `body` with its list's variables recorded, checks the text
/// re-parses to what `body` parsed to, and returns the text.
fn assert_renders_as_written(body: &str) -> String {
    let parsed = parse(body);
    let in_list = InList.fold_library(parsed.clone()).unwrap();
    assert_ne!(parsed, in_list, "no list's variable was recorded");

    let rendered = write_to_string(&in_list).unwrap();

    let reparsed = parse_program(&rendered, &FileId::default(), &CompilerOptions::default())
        .unwrap_or_else(|e| panic!("Rendered text did not parse: {e:?}\n{rendered}"));
    assert_eq!(parsed, reparsed, "{rendered}");
    rendered
}

#[test]
fn write_to_string_when_list_variable_then_written_through_list_name() {
    let rendered = assert_renders_as_written("GVL.nCount := GVL.nCount + 1;");

    assert!(
        rendered.contains("GVL.nCount := ( GVL.nCount + 1 )"),
        "{rendered}"
    );
}

#[test]
fn write_to_string_when_method_receiver_starts_at_list_variable_then_written_through_list_name() {
    let rendered = assert_renders_as_written("r := GVL.queue.Count(n := 1);");

    assert!(rendered.contains("r := GVL.queue."), "{rendered}");
}
