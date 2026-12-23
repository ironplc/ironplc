//! Tests of the globals that hold the variables of a named global variable
//! list (a TwinCAT `.TcGVL`).

use ironplc_dsl::common::{GlobalVariableList, Library, LibraryElementKind};
use ironplc_dsl::core::{FileId, Id};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use spec_test_macro::spec_test;

use super::tests::{analyze_clean, globals, resolve};

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// The `VAR_GLOBAL` blocks of `declarations` as the list `name`, the way
/// `ironplc-sources` reads a `.TcGVL`.
fn list(name: &str, declarations: &str) -> LibraryElementKind {
    let parsed = parse_program(declarations, &FileId::default(), &twincat()).unwrap();
    let variables = parsed
        .elements
        .into_iter()
        .flat_map(|element| match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => decls,
            other => panic!("a list holds VAR_GLOBAL blocks, not {other:?}"),
        })
        .collect();
    LibraryElementKind::GlobalVariableList(GlobalVariableList {
        name: Id::from(name),
        variables,
    })
}

#[spec_test(REQ_EM_lowering_055)]
fn resolve_when_lists_declare_variables_then_globals_after_top_level_before_configuration() {
    let source = "
VAR_GLOBAL
  top : INT;
END_VAR
PROGRAM main
VAR r : INT; END_VAR
r := GVL_A.n + GVL_B.n;
END_PROGRAM
CONFIGURATION config
  VAR_GLOBAL cfg : INT; END_VAR
  RESOURCE res ON PLC
    VAR_GLOBAL own : INT; END_VAR
    TASK t(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM p WITH t : main;
  END_RESOURCE
END_CONFIGURATION
";
    let mut library: Library = parse_program(source, &FileId::default(), &twincat()).unwrap();
    library.elements.push(list(
        "GVL_A",
        "VAR_GLOBAL n : INT; END_VAR VAR_GLOBAL CONSTANT c : INT := 1; END_VAR",
    ));
    library
        .elements
        .push(list("GVL_B", "VAR_GLOBAL n : INT; END_VAR"));
    let (library, _) = analyze_clean(&library, &twincat());

    let model = resolve(&library, &twincat());

    assert_eq!(
        globals(&model),
        [
            "top: Declared(TopLevel)",
            "GVL_A.n: Declared(TopLevel)",
            "GVL_A.c: Declared(TopLevel)",
            "GVL_B.n: Declared(TopLevel)",
            "cfg: Declared(Configuration)",
            "own: Declared(Resource)",
        ]
    );
    let resource_globals: Vec<_> = model
        .configurations()
        .iter()
        .flat_map(|config| &config.resources)
        .flat_map(|resource| &resource.globals)
        .collect();
    assert_eq!(resource_globals.len(), 1, "only the resource's own global");
}
