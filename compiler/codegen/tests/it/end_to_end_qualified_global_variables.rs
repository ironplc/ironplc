//! End-to-end test for global variables written with a library prefix
//! (`--allow-qualified-names`): `Lib.C` is the global variable `C` the
//! library declares, so a program that writes the prefix runs as one that
//! does not, wherever the name is.

use ironplc_analyzer::{stages::analyze_with_library_files, LibraryFiles};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;

use crate::common::Snapshot;

/// What the project `BROTLib`, loaded alongside the program, declares.
const BROT_LIB: &str = "
VAR_GLOBAL CONSTANT
    SCALE : DINT := 7;
END_VAR
VAR_GLOBAL
    blinks : DINT := 2;
END_VAR
";

/// The program, with `prefix` written before each name of a library
/// variable.
fn main_source(prefix: &str) -> String {
    format!(
        "PROGRAM main
VAR
    initialized : DINT := {prefix}SCALE;
    expression : DINT;
    target : DINT;
    bound : ARRAY[0..{prefix}SCALE] OF DINT;
    last : DINT;
END_VAR
expression := {prefix}SCALE * 3 + {prefix}blinks;
{prefix}blinks := {prefix}blinks + 1;
target := {prefix}blinks;
bound[{prefix}SCALE] := 5;
last := bound[7];
END_PROGRAM"
    )
}

/// Runs `main_source(prefix)` once and returns its variables' values.
fn run(prefix: &str) -> [i32; 4] {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let lib_file = FileId::from_string("BROTLib/GVL.st");
    let lib = parse_program(BROT_LIB, &lib_file, &options).unwrap();
    let main = parse_program(
        &main_source(prefix),
        &FileId::from_string("main.st"),
        &options,
    )
    .unwrap();
    let mut files = LibraryFiles::new();
    files.insert(lib_file, "BROTLib");

    let (analyzed, context) = analyze_with_library_files(&[&main, &lib], &files, &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );

    let snapshot = Snapshot::run_analyzed(&analyzed, &context, &options);
    [
        snapshot.read_as::<i32>("initialized"),
        snapshot.read_as::<i32>("expression"),
        snapshot.read_as::<i32>("target"),
        snapshot.read_as::<i32>("last"),
    ]
}

#[test]
fn end_to_end_when_globals_have_library_prefix_then_values_computed() {
    assert_eq!(run("BROTLib."), [7, 23, 3, 5]);
}

#[test]
fn end_to_end_when_globals_have_library_prefix_then_runs_as_unprefixed() {
    assert_eq!(run("BROTLib."), run(""));
}
