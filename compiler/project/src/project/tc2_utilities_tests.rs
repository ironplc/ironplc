//! Tests that the `Tc2_Utilities` data type `TIMESTRUCT` resolves exactly
//! when the library is activated, under its bare name and under the
//! library-qualified name `Tc2_Utilities.TIMESTRUCT`, and that a user
//! function named like one of its functions is a duplicate
//! (`specs/design/library-interfaces/tc2-utilities.md`).

use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use ironplc_sources::LibraryName;

use super::{MemoryBackedProject, Project};

/// Analyzes `source` with `Tc2_Utilities` activated when `activate` is set,
/// and returns the diagnostics. `Tc2_System` is always activated: the
/// library's functions return its `T_MaxString`, and a project that
/// references `Tc2_Utilities` references `Tc2_System` too. The extensions
/// are the ones `Tc2_System`'s declarations use.
fn semantic(source: &str, activate: bool) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    let mut project = MemoryBackedProject::new(CompilerOptions {
        allow_qualified_names: true,
        allow_top_level_var_global: true,
        allow_constant_initializer_expressions: true,
        allow_constant_type_params: true,
        ..CompilerOptions::default()
    });
    let mut libraries = vec![LibraryName::from("Tc2_System")];
    if activate {
        libraries.push(LibraryName::from("Tc2_Utilities"));
    }
    project.set_activated_libraries(libraries);
    project.add_source(FileId::from_string("main.st"), source.to_owned());
    project.semantic()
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
