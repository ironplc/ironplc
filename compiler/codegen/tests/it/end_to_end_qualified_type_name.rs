//! End-to-end test for a library prefix on a type name
//! (`--allow-qualified-type-names`): a type written `BROTLib.E_Blink`, with
//! the sibling project `BROTLib` loaded alongside, runs as `E_Blink` does.

use ironplc_analyzer::stages::analyze_with_library_files;
use ironplc_analyzer::LibraryFiles;
use ironplc_dsl::common::Library;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_parser::parse_program;

use crate::common::Snapshot;

const BROTLIB: &str = "TYPE E_Blink : (off, slow, fast); END_TYPE

FUNCTION_BLOCK FB_EventLog
VAR_OUTPUT
    count : DINT;
END_VAR
count := count + 1;
END_FUNCTION_BLOCK";

const APP: &str = "PROGRAM main
VAR
    blink : BROTLib.E_Blink := BROTLib.E_Blink.fast;
    log : BROTLib.FB_EventLog;
    code : DINT;
    count : DINT;
END_VAR
CASE blink OF
    BROTLib.E_Blink.slow: code := 1;
    BROTLib.E_Blink.fast: code := 2;
END_CASE;
log();
log();
count := log.count;
END_PROGRAM";

#[test]
fn end_to_end_when_type_names_prefixed_with_loaded_library_then_runs_as_unprefixed() {
    let options = CompilerOptions {
        allow_qualified_type_names: true,
        allow_dotted_enum_value: true,
        ..CompilerOptions::default()
    };
    let library_file = FileId::from_string("BROTLib/types.st");
    let app_file = FileId::from_string("App/main.st");
    let brotlib = parse_program(BROTLIB, &library_file, &options).unwrap();
    let app = parse_program(APP, &app_file, &options).unwrap();
    let mut library_files = LibraryFiles::new();
    library_files.insert(library_file, "BROTLib");
    library_files.insert(app_file, "App");

    let sources: Vec<&Library> = vec![&brotlib, &app];
    let (analyzed, context) =
        analyze_with_library_files(&sources, &library_files, &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );

    let snapshot = Snapshot::run_analyzed(&analyzed, &context, &options);
    assert_eq!(snapshot.read_as::<i32>("blink"), 2);
    assert_eq!(snapshot.read_as::<i32>("code"), 2);
    assert_eq!(snapshot.read_as::<i32>("count"), 2);
}
