//! Spec conformance tests for a library prefix of more than one level on a
//! type name (analyzer-owned requirements).
//!
//! The fixtures stand in for the CODESYS libraries TcUnit reaches this way,
//! and declare only what the tests name: `SysFile` references
//! `SysTypes2 Interfaces` as `SysTypes`, `SysDir` references
//! `CmpErrors2 Interfaces` as `CmpErrors` and `SysTypes2 Interfaces` as
//! `SysTypes`, and `Outer` references `SysFile` by its name. The project `App`
//! references `Outer` as `Out` and `SysTypes2 Interfaces` as `SysTypes`.
//!
//! See `specs/design/compatibility-libraries.md` and ADR-0093.

use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

use crate::library_files::LibraryFiles;
use crate::stages::analyze_with_library_files;

/// Each fixture library: its file, its name and what it declares.
const LIBRARIES: [(&str, &str, &str); 5] = [
    (
        "sysfile.st",
        "SysFile",
        "TYPE ACCESS_MODE : (AM_READ, AM_WRITE); END_TYPE",
    ),
    (
        "systypes.st",
        "SysTypes2 Interfaces",
        "TYPE RTS_IEC_HANDLE : DWORD; END_TYPE TYPE RTS_IEC_RESULT : UDINT; END_TYPE",
    ),
    (
        "cmperrors.st",
        "CmpErrors2 Interfaces",
        "TYPE ERR_CODE : UDINT; END_TYPE",
    ),
    ("sysdir.st", "SysDir", "TYPE DIR_MODE : (DM_ANY); END_TYPE"),
    ("outer.st", "Outer", "TYPE OUTER_T : INT; END_TYPE"),
];

/// Each fixture reference: the library, the library it references and the
/// namespace it gives it.
const REFERENCES: [(&str, &str, Option<&str>); 6] = [
    ("App", "Outer", Some("Out")),
    ("App", "SysTypes2 Interfaces", Some("SysTypes")),
    ("SysFile", "SysTypes2 Interfaces", Some("SysTypes")),
    ("SysDir", "CmpErrors2 Interfaces", Some("CmpErrors")),
    ("SysDir", "SysTypes2 Interfaces", Some("SysTypes")),
    ("Outer", "SysFile", None),
];

/// The diagnostics of analyzing a program that declares a variable of type
/// `type_name`, written in a file of the library `library`, or of none.
fn diagnostics_in(library: Option<&str>, type_name: &str) -> Vec<Diagnostic> {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let mut files = LibraryFiles::new();
    let mut sources = Vec::new();
    for (file, name, text) in LIBRARIES {
        let file = FileId::from_string(file);
        sources.push(parse_program(text, &file, &options).unwrap());
        files.insert(file, name);
    }
    for (from, to, namespace) in REFERENCES {
        files.insert_reference(from, to, namespace);
    }
    let main = FileId::from_string("main.st");
    if let Some(library) = library {
        files.insert(main.clone(), library);
    }
    sources.push(
        parse_program(
            &format!("PROGRAM main VAR v : {type_name}; END_VAR END_PROGRAM"),
            &main,
            &options,
        )
        .unwrap(),
    );
    let inputs: Vec<_> = sources.iter().collect();
    match analyze_with_library_files(&inputs, &files, &options) {
        Ok((_library, context)) => context.diagnostics().to_vec(),
        Err(diagnostics) => diagnostics,
    }
}

/// The problem codes of [`diagnostics_in`], for a file of no library.
fn codes_of(type_name: &str) -> Vec<String> {
    diagnostics_in(None, type_name)
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

/// REQ-CL-analyzer-016: A type name may carry a library prefix of any number
/// of levels; each further level names the namespace of a reference of the
/// library before it, and the last level's library must declare the type.
#[spec_test(REQ_CL_analyzer_016)]
fn analyzer_spec_req_cl_016_prefix_levels_follow_references() {
    // The forms TcUnit writes.
    assert!(codes_of("SysFile.SysTypes.RTS_IEC_HANDLE").is_empty());
    assert!(codes_of("SysFile.SysTypes.RTS_IEC_RESULT").is_empty());
    // Another library that references the same one.
    assert!(codes_of("SysDir.SysTypes.RTS_IEC_HANDLE").is_empty());
    // Three levels.
    assert!(codes_of("Outer.SysFile.SysTypes.RTS_IEC_HANDLE").is_empty());
    // A reference with no namespace is named by its library's name.
    assert!(codes_of("Outer.SysFile.ACCESS_MODE").is_empty());
    // The last level's library does not declare the type.
    assert_eq!(
        codes_of("SysFile.SysTypes.ACCESS_MODE"),
        [Problem::QualifiedTypeNameLibraryMismatch.code()]
    );
}

/// REQ-CL-analyzer-017: A level that names no library is reported: a first
/// level that names no library or project of the build, or a further level
/// that names no reference of the library before it.
#[spec_test(REQ_CL_analyzer_017)]
fn analyzer_spec_req_cl_017_level_naming_no_library_reported() {
    // No library is named Nonsense.
    assert_eq!(
        codes_of("Nonsense.SysTypes.RTS_IEC_HANDLE"),
        [Problem::QualifiedTypeNameLevelNotLibrary.code()]
    );
    // SysFile references nothing as CmpErrors; SysDir does.
    assert_eq!(
        codes_of("SysFile.CmpErrors.ERR_CODE"),
        [Problem::QualifiedTypeNameLevelNotLibrary.code()]
    );
    assert!(codes_of("SysDir.CmpErrors.ERR_CODE").is_empty());
}

/// REQ-CL-analyzer-018: A first level that names the library the file writing
/// it belongs to is reported.
#[spec_test(REQ_CL_analyzer_018)]
fn analyzer_spec_req_cl_018_first_level_naming_own_library_reported() {
    let codes: Vec<String> = diagnostics_in(Some("SysFile"), "SysFile.SysTypes.RTS_IEC_HANDLE")
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect();
    assert_eq!(codes, [Problem::QualifiedTypeNameOwnLibrary.code()]);
    // Written in another library, the same prefix is accepted.
    assert!(diagnostics_in(Some("SysDir"), "SysFile.SysTypes.RTS_IEC_HANDLE").is_empty());
}

/// The problem codes of [`diagnostics_in`], for a file of the project `App`.
fn codes_in_app(type_name: &str) -> Vec<String> {
    diagnostics_in(Some("App"), type_name)
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

/// REQ-CL-analyzer-019: The first level names the library that the library
/// or project of the file references by that namespace.
#[spec_test(REQ_CL_analyzer_019)]
fn analyzer_spec_req_cl_019_first_level_names_reference_by_namespace() {
    // A namespace that is no library's name, as TcUnit's `IBaseLibrary`.
    assert!(codes_in_app("SysTypes.RTS_IEC_HANDLE").is_empty());
    assert!(codes_in_app("Out.OUTER_T").is_empty());
    assert!(codes_in_app("out.OUTER_T").is_empty());
    // The levels after it follow the referenced library's references.
    assert!(codes_in_app("Out.SysFile.SysTypes.RTS_IEC_HANDLE").is_empty());
    // The library of the namespace must declare the type.
    assert_eq!(
        codes_in_app("SysTypes.OUTER_T"),
        [Problem::QualifiedTypeNameLibraryMismatch.code()]
    );
    // A library the project does not reference is named by its name.
    assert!(codes_in_app("SysFile.ACCESS_MODE").is_empty());
    // The namespace is the project's: another file does not have it.
    assert_eq!(
        codes_of("Out.OUTER_T"),
        [Problem::QualifiedTypeNameLibraryMismatch.code()]
    );
}

/// REQ-CL-analyzer-020: A first level that names a library by its name is
/// reported when the file's library or project references that library by
/// another namespace.
#[spec_test(REQ_CL_analyzer_020)]
fn analyzer_spec_req_cl_020_library_name_reported_when_namespace_differs() {
    assert_eq!(
        codes_in_app("Outer.OUTER_T"),
        [Problem::QualifiedTypeNameLibraryMismatch.code()]
    );
    assert_eq!(
        codes_in_app("Outer.SysFile.ACCESS_MODE"),
        [Problem::QualifiedTypeNameLevelNotLibrary.code()]
    );
    // A file of no project names the library by its name.
    assert!(codes_of("Outer.OUTER_T").is_empty());
}

#[test]
fn analyze_when_library_name_written_for_namespace_then_diagnostic_names_namespace() {
    let diagnostics = diagnostics_in(Some("App"), "Outer.OUTER_T");
    let diagnostic = &diagnostics[0];
    let source = "PROGRAM main VAR v : Outer.OUTER_T; END_VAR END_PROGRAM";
    let start = source.find("Outer").unwrap();
    assert_eq!(diagnostic.primary.location.start, start);
    assert!(
        diagnostic
            .described
            .iter()
            .any(|context| context == "namespace=Out"),
        "the diagnostic must name the namespace: {diagnostic:?}"
    );
}

#[test]
fn analyze_when_prefix_levels_differ_in_case_then_accepted() {
    assert!(codes_of("sysfile.SYSTYPES.rts_iec_handle").is_empty());
}

#[test]
fn analyze_when_level_is_referenced_library_name_not_namespace_then_level_not_library() {
    // `Outer` references `SysFile`, but a level after `SysFile` must be the
    // namespace `SysTypes`, not a library's name.
    assert_eq!(
        codes_of("Outer.SysFile.SysDir.DIR_MODE"),
        [Problem::QualifiedTypeNameLevelNotLibrary.code()]
    );
}

#[test]
fn analyze_when_level_not_library_then_label_on_that_level() {
    let diagnostics = diagnostics_in(None, "SysFile.CmpErrors.ERR_CODE");
    let diagnostic = &diagnostics[0];
    let source = "PROGRAM main VAR v : SysFile.CmpErrors.ERR_CODE; END_VAR END_PROGRAM";
    let start = source.find("CmpErrors").unwrap();
    assert_eq!(diagnostic.primary.location.start, start);
    assert_eq!(diagnostic.primary.location.end, start + "CmpErrors".len());
}

#[test]
fn analyze_when_chained_type_not_declared_then_only_undeclared_type_reported() {
    assert_eq!(
        codes_of("SysFile.SysTypes.RTS_MISSING"),
        [Problem::UndeclaredUnknownType.code()]
    );
}
