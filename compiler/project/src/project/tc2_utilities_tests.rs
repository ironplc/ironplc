//! Tests that the `Tc2_Utilities` data type `TIMESTRUCT` and string
//! functions resolve exactly when the library is activated, that the data
//! type resolves under the library-qualified name `Tc2_Utilities.TIMESTRUCT`,
//! that the library needs `Tc2_System` active alongside it for
//! `T_MaxString`, and that a user function named like one of its functions
//! is a duplicate (`specs/design/library-interfaces/tc2-utilities.md`).

use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use ironplc_sources::LibraryName;

use super::{MemoryBackedProject, Project};

/// Analyzes `source` with the named libraries activated, and returns the
/// diagnostics. The options allow a library prefix and the extensions
/// `Tc2_System`'s own declarations use.
fn semantic_with(source: &str, libraries: &[&str]) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    let mut project = MemoryBackedProject::new(CompilerOptions {
        allow_qualified_names: true,
        allow_top_level_var_global: true,
        allow_constant_initializer_expressions: true,
        allow_constant_type_params: true,
        ..CompilerOptions::default()
    });
    project.set_activated_libraries(libraries.iter().copied().map(LibraryName::from).collect());
    project.add_source(FileId::from_string("main.st"), source.to_owned());
    project.semantic()
}

/// Analyzes `source` with `Tc2_Utilities` activated when `activate` is set,
/// and returns the diagnostics. `Tc2_System` is always activated: the
/// library's functions use its `T_MaxString`, and a project that references
/// `Tc2_Utilities` references `Tc2_System` too.
fn semantic(source: &str, activate: bool) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    if activate {
        semantic_with(source, &["Tc2_System", "Tc2_Utilities"])
    } else {
        semantic_with(source, &["Tc2_System"])
    }
}

const BARE: &str = "PROGRAM main
VAR
    t : TIMESTRUCT;
END_VAR
    t.wYear := 2026;
END_PROGRAM";

const QUALIFIED: &str = "PROGRAM main
VAR
    t : Tc2_Utilities.TIMESTRUCT;
    u : tc2_utilities.TIMESTRUCT;
    b : TIMESTRUCT;
END_VAR
    t.wYear := 2026;
    u := t;
    b := u;
END_PROGRAM";

#[test]
fn semantic_when_tc2_utilities_activated_then_timestruct_resolves() {
    let result = semantic(BARE, true);
    assert!(
        result.is_empty(),
        "expected clean analysis, got: {result:?}"
    );
}

#[test]
fn semantic_when_tc2_utilities_not_activated_then_timestruct_undefined() {
    // Dormant by default: the type is undeclared without activation.
    assert!(!semantic(BARE, false).is_empty());
}

#[test]
fn semantic_when_timestruct_qualified_by_library_then_same_type_as_bare() {
    let result = semantic(QUALIFIED, true);
    assert!(
        result.is_empty(),
        "expected clean analysis, got: {result:?}"
    );
}

/// `REQ-CL-analyzer-007`: a user-defined function named `BYTE_TO_HEXSTR` is a
/// duplicate of the activated library's, not an override of it.
#[test]
fn semantic_when_user_function_named_like_hexstr_function_then_duplicate() {
    let result = semantic(
        "FUNCTION BYTE_TO_HEXSTR : STRING
VAR_INPUT
    in : BYTE;
END_VAR
    BYTE_TO_HEXSTR := 'user';
END_FUNCTION",
        true,
    );
    assert!(
        result
            .iter()
            .any(|d| d.code == Problem::FunctionDeclNameDuplicated.code()),
        "expected P4016 for the duplicated library function, got: {result:?}"
    );
}

const STRING_CALLS: &str = "PROGRAM main
VAR
    s : STRING;
END_VAR
    s := F_LTrim(in := '  a');
    s := F_RTrim(in := 'a  ');
    s := F_ToLCase(in := 'A');
    s := F_ToUCase(in := 'a');
END_PROGRAM";

#[test]
fn semantic_when_tc2_system_and_tc2_utilities_activated_then_string_functions_resolve() {
    let result = semantic(STRING_CALLS, true);
    assert!(
        result.is_empty(),
        "expected clean analysis, got: {result:?}"
    );
}

#[test]
fn semantic_when_tc2_utilities_activated_without_tc2_system_then_t_maxstring_undeclared() {
    let result = semantic_with(STRING_CALLS, &["Tc2_Utilities"]);
    assert!(
        result.iter().any(|d| d.code == "P2008"
            && d.described.iter().any(|s| s == "identifier=T_MaxString")),
        "expected T_MaxString to be undeclared, got: {result:?}"
    );
}

#[test]
fn semantic_when_tc2_utilities_not_activated_then_string_function_undeclared() {
    // Dormant by default: the function is undeclared without activation.
    let result = semantic(STRING_CALLS, false);
    assert!(
        result.iter().any(|d| d.code == "P4017"),
        "expected an undeclared function, got: {result:?}"
    );
}

/// `REQ-CL-analyzer-007`: a user-defined function named `F_LTrim` is a
/// duplicate of the activated library's, not an override of it.
#[test]
fn semantic_when_user_function_named_like_string_function_then_duplicate() {
    let result = semantic(
        "FUNCTION F_LTrim : INT
VAR_INPUT
    in : INT;
END_VAR
    F_LTrim := in;
END_FUNCTION",
        true,
    );
    assert!(
        result
            .iter()
            .any(|d| d.code == Problem::FunctionDeclNameDuplicated.code()),
        "expected P4016 for the duplicated library function, got: {result:?}"
    );
}
