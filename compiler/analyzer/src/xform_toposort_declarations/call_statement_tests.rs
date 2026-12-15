//! Tests of the dependency a call statement `F(args);` makes, which may call
//! a function (`--allow-function-call-statement`).

use ironplc_dsl::common::*;
use ironplc_dsl::core::Id;

use super::{apply, reachable};
use crate::test_helpers::parse_only;

/// The names of the POUs of `library`, in order.
fn order(library: &Library) -> Vec<String> {
    library
        .elements
        .iter()
        .filter_map(|element| match element {
            LibraryElementKind::FunctionDeclaration(function) => Some(function.name.to_string()),
            LibraryElementKind::ProgramDeclaration(program) => Some(program.name.to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn apply_when_statement_calls_function_then_function_reachable_and_ordered_first() {
    let program = "
        PROGRAM main
            LOG('x');
        END_PROGRAM

        FUNCTION LOG : BOOL
        VAR_INPUT S : STRING; END_VAR
            LOG := TRUE;
        END_FUNCTION";

    let library = apply(parse_only(program)).unwrap();
    let reachable = reachable(&library).unwrap();

    assert_eq!(order(&library), ["LOG", "main"]);
    assert!(reachable.contains(&Id::from("LOG")));
}

#[test]
fn apply_when_statement_invokes_instance_with_pou_name_then_no_dependency() {
    // `main` invokes an instance whose name is the name of a program, which
    // is not a function, so the statement makes no edge to it, and no cycle.
    let program = "
        FUNCTION_BLOCK FB_A
        END_FUNCTION_BLOCK

        PROGRAM other
        VAR main : FB_A; END_VAR
            main();
        END_PROGRAM

        PROGRAM main
        END_PROGRAM";

    let library = apply(parse_only(program)).unwrap();

    assert!(reachable(&library).is_ok());
}
