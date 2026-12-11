//! Tests that the `Tc2_Utilities` data type `TIMESTRUCT` resolves exactly
//! when the library is activated, under its bare name and under the
//! library-qualified name `Tc2_Utilities.TIMESTRUCT`
//! (`specs/design/library-interfaces/tc2-utilities.md`).

use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_sources::LibraryName;

use super::{MemoryBackedProject, Project};

/// Analyzes `source` with `Tc2_Utilities` activated when `activate` is set,
/// and returns the diagnostics.
fn semantic(source: &str, activate: bool) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    let mut project = MemoryBackedProject::new(CompilerOptions {
        allow_qualified_type_names: true,
        ..CompilerOptions::default()
    });
    if activate {
        project.set_activated_libraries(vec![LibraryName::from("Tc2_Utilities")]);
    }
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
