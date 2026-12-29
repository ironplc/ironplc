//! Tests that the `twincat` base set's ST sources declare `BOOL_TO_STRING`
//! and `ST_LibVersion`, with or without a discovered project file, and that
//! no other base set does (`specs/design/base-sets-and-library-definitions.md`).

use std::fs;
use std::path::Path;

use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_sources::LibraryName;
use tempfile::TempDir;

use super::{FileBackedProject, MemoryBackedProject, Project};

/// A library's own version constant, written as AstroBROT writes it, and a
/// call of `BOOL_TO_STRING`.
const PROGRAM: &str = "VAR_GLOBAL CONSTANT
    stLibVersion : ST_LibVersion := (
        iMajor := 0, iMinor := 5, iBuild := 0, iRevision := 0,
        nFlags := 1, sVersion := '0.5.0');
END_VAR
PROGRAM main
VAR
    major : UINT;
    s : STRING;
END_VAR
    major := stLibVersion.iMajor;
    s := BOOL_TO_STRING(TRUE);
END_PROGRAM";

/// Analyzes `PROGRAM` as a single file and returns the diagnostics.
fn semantic_of_file(options: CompilerOptions) -> Vec<Diagnostic> {
    let mut project = MemoryBackedProject::new(options);
    project.add_source(FileId::from_string("main.st"), PROGRAM.to_owned());
    project.semantic()
}

/// Writes `PROGRAM` as a TwinCAT project that references no library.
fn write_plcproj(dir: &Path) {
    fs::write(dir.join("main.st"), PROGRAM).unwrap();
    fs::write(
        dir.join("proj.plcproj"),
        r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="main.st" />
  </ItemGroup>
</Project>"#,
    )
    .unwrap();
}

/// Analyzes `PROGRAM` as a discovered TwinCAT project and returns the
/// diagnostics.
fn semantic_of_plcproj(options: CompilerOptions) -> Vec<Diagnostic> {
    let dir = TempDir::new().unwrap();
    write_plcproj(dir.path());
    let mut project = FileBackedProject::with_options(options);
    let errors = project.initialize(dir.path());
    assert!(errors.is_empty(), "unexpected discovery errors: {errors:?}");
    project.semantic()
}

#[spec_test_macro::spec_test(REQ_BSD_project_001)]
fn semantic_when_twincat_then_bool_to_string_and_st_lib_version_declared() {
    let options = CompilerOptions::from_profile(Profile::TwinCat);

    let file = semantic_of_file(options);
    assert!(file.is_empty(), "single file: {file:?}");

    let project = semantic_of_plcproj(options);
    assert!(project.is_empty(), "project: {project:?}");
}

// REQ-BSD-sources-005
#[test]
fn semantic_when_ed2_and_plcproj_then_bool_to_string_undeclared() {
    let diagnostics = semantic_of_plcproj(CompilerOptions::default());

    assert!(
        diagnostics
            .iter()
            .any(|d| d.described.iter().any(|t| t.contains("BOOL_TO_STRING"))
                || d.primary.message.contains("BOOL_TO_STRING")),
        "{diagnostics:?}"
    );
}

#[test]
fn semantic_when_ed2_and_single_file_then_not_declared() {
    assert!(!semantic_of_file(CompilerOptions::default()).is_empty());
}

/// `Tc2_BuiltIns` is no longer a bundled library, so naming it reports that.
#[test]
fn semantic_when_tc2_builtins_activated_then_library_not_found() {
    let mut project = MemoryBackedProject::new(CompilerOptions::from_profile(Profile::TwinCat));
    project.set_activated_libraries(vec![LibraryName::from("Tc2_BuiltIns")]);
    project.add_source(FileId::from_string("main.st"), PROGRAM.to_owned());

    let diagnostics = project.semantic();

    assert!(
        diagnostics.iter().any(|d| d.code == "P6011"),
        "{diagnostics:?}"
    );
}

/// A program's own declaration named like one of the base set's sources is
/// a duplicate, as one named like a library's is.
#[test]
fn semantic_when_twincat_and_program_declares_bool_to_string_then_duplicate() {
    let mut project = MemoryBackedProject::new(CompilerOptions::from_profile(Profile::TwinCat));
    project.add_source(
        FileId::from_string("main.st"),
        "FUNCTION BOOL_TO_STRING : STRING VAR_INPUT IN : BOOL; END_VAR \
         BOOL_TO_STRING := 'yes'; END_FUNCTION"
            .to_owned(),
    );

    assert!(!project.semantic().is_empty());
}
