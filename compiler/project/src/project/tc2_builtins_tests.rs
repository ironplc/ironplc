//! Tests that the `Tc2_BuiltIns` data type `ST_LibVersion` resolves exactly
//! when the library is activated: implicitly by discovering a TwinCAT
//! project, or explicitly (`specs/design/library-interfaces/tc2-builtins.md`).

use std::fs;

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_sources::LibraryName;
use tempfile::TempDir;

use super::{FileBackedProject, MemoryBackedProject, Project};

/// A library's own version constant, written as AstroBROT writes it.
const LIB_VERSION_PROGRAM: &str = "VAR_GLOBAL CONSTANT
    stLibVersion : ST_LibVersion := (
        iMajor := 0, iMinor := 5, iBuild := 0, iRevision := 0,
        nFlags := 1, sVersion := '0.5.0');
END_VAR
PROGRAM main
VAR
    major : UINT;
END_VAR
    major := stLibVersion.iMajor;
END_PROGRAM";

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// Analyzes `source` with `Tc2_BuiltIns` activated when `activate` is set,
/// and returns the diagnostics.
fn semantic(source: &str, activate: bool) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    let mut project = MemoryBackedProject::new(twincat());
    if activate {
        project.set_activated_libraries(vec![LibraryName::from("Tc2_BuiltIns")]);
    }
    project.add_source(FileId::from_string("main.st"), source.to_owned());
    project.semantic()
}

#[test]
fn semantic_when_tc2_builtins_activated_then_st_lib_version_resolves() {
    let result = semantic(LIB_VERSION_PROGRAM, true);
    assert!(
        result.is_empty(),
        "expected clean analysis, got: {result:?}"
    );
}

#[test]
fn semantic_when_tc2_builtins_not_activated_then_st_lib_version_undefined() {
    // Dormant by default: the type is undeclared without activation.
    assert!(!semantic(LIB_VERSION_PROGRAM, false).is_empty());
}

#[test]
fn semantic_when_plcproj_has_no_references_then_st_lib_version_resolves() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("main.st"), LIB_VERSION_PROGRAM).unwrap();
    fs::write(
        dir.path().join("proj.plcproj"),
        r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="main.st" />
  </ItemGroup>
</Project>"#,
    )
    .unwrap();

    let mut project = FileBackedProject::with_options(twincat());
    let errors = project.initialize(dir.path());
    assert!(errors.is_empty(), "unexpected discovery errors: {errors:?}");

    // Discovery alone activated the implicit Tc2_BuiltIns.
    let result = project.semantic();
    assert!(
        result.is_empty(),
        "expected clean analysis, got: {result:?}"
    );
}
