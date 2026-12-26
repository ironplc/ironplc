//! A named global variable list: the `VAR_GLOBAL` blocks of a TwinCAT
//! `.TcGVL`, which `ironplc-sources` reads with the list's name.
//!
//! Structured Text has no syntax for the name, so the list cannot round
//! trip to itself: it renders as its blocks, with the name in a comment,
//! and those blocks re-parse to the list's variables.

use super::common::*;
use dsl::common::{GlobalVariableList, Library, LibraryElementKind};
use dsl::core::Id;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

#[test]
fn write_to_string_when_global_variable_list_then_blocks_reparse_to_its_variables() {
    let source = "
VAR_GLOBAL CONSTANT
   cLimit : INT := 5;
END_VAR
VAR_GLOBAL
   nCount : INT;
END_VAR
";
    let parsed = parse_program(source, &FileId::default(), &twincat()).unwrap();
    let variables: Vec<_> = parsed
        .elements
        .into_iter()
        .flat_map(|element| match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => decls,
            other => panic!("expected VAR_GLOBAL blocks, found {other:?}"),
        })
        .collect();
    let library = Library {
        elements: vec![LibraryElementKind::GlobalVariableList(GlobalVariableList {
            name: Id::from("GVL_Main"),
            qualified_only: false,
            variables: variables.clone(),
        })],
    };

    let rendered = write_to_string(&library).unwrap();

    assert!(
        rendered.starts_with("(* global variable list GVL_Main *)"),
        "{rendered}"
    );
    let reparsed = parse_program(&rendered, &FileId::default(), &twincat()).unwrap();
    let reparsed: Vec<_> = reparsed
        .elements
        .into_iter()
        .flat_map(|element| match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => decls,
            other => panic!("expected VAR_GLOBAL blocks, found {other:?}"),
        })
        .collect();
    assert_eq!(variables, reparsed);
}
