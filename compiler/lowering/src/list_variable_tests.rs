//! Tests of lowering a body that names a variable of a named global
//! variable list (a TwinCAT `.TcGVL`) through the list's name.
//!
//! Each test that checks a requirement of `specs/design/lowered-program.md`
//! names it.

use ironplc_dsl::common::{GlobalVariableList, Library, LibraryElementKind};
use ironplc_dsl::core::{FileId, Id};
use ironplc_ir::lowered::{Owner, Section};
use ironplc_parser::options::CompilerOptions;
use ironplc_parser::parse_program;

use crate::test_support::{lower_library_bodies, options};

fn with_lists() -> CompilerOptions {
    CompilerOptions {
        allow_top_level_var_global: true,
        ..options()
    }
}

/// `source`, with the list `GVL_A` that declares `Counter`.
fn library(source: &str) -> Library {
    let mut library = parse_program(source, &FileId::default(), &with_lists()).unwrap();
    let list = parse_program(
        "VAR_GLOBAL Counter : DINT := 5; END_VAR",
        &FileId::default(),
        &with_lists(),
    )
    .unwrap();
    let variables = list
        .elements
        .into_iter()
        .flat_map(|element| match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => decls,
            other => panic!("a list holds VAR_GLOBAL blocks, not {other:?}"),
        })
        .collect();
    library
        .elements
        .push(LibraryElementKind::GlobalVariableList(GlobalVariableList {
            name: Id::from("GVL_A"),
            variables,
        }));
    library
}

/// REQ-LOW-lowering-231: a list's variable is one global, named as the
/// list's name and the variable's, and every body that names it through
/// the list names the same variable.
#[test]
fn lower_statement_when_bodies_name_list_variable_then_same_global() {
    let outcome = lower_library_bodies(
        &library(
            "FUNCTION F : DINT
             GVL_A.Counter := GVL_A.Counter + 1;
             F := GVL_A.Counter;
             END_FUNCTION
             PROGRAM main
             gvl_a.counter := 0;
             END_PROGRAM",
        ),
        &["F", "main"],
        &with_lists(),
    );

    let globals: Vec<_> = outcome
        .variables
        .iter()
        .filter(|variable| variable.owner() == Owner::Global)
        .map(|variable| (variable.name().to_string(), variable.section()))
        .collect();
    assert_eq!(globals, [("GVL_A.Counter".to_string(), Section::Global)]);
    assert_eq!(
        outcome.statements[0],
        "assign v0 (add i32s (read i32s v0) (const i32s 1))"
    );
    assert_eq!(outcome.statements[2], "assign v0 (const i32s 0)");
}
