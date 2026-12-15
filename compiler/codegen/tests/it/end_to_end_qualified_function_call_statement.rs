//! End-to-end test for a function called as a statement with a library
//! prefix (`TcUnit.RUN();`, REQ-CL-analyzer-014): `Lib.F(args);` runs the
//! function `F` the library declares for its effects, as `F(args);` does,
//! so its in-outs and outputs reach their targets.

use ironplc_analyzer::{stages::analyze_with_library_files, LibraryFiles};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;

use crate::common::Snapshot;

/// What the project `TcUnit`, loaded alongside the program, declares.
/// `RUN` counts its calls in the in-out `n`; `Split` writes an output.
const TC_UNIT: &str = "
FUNCTION RUN : BOOL
VAR_IN_OUT n : INT; END_VAR
    n := n + 1;
    RUN := TRUE;
END_FUNCTION

FUNCTION Split : INT
VAR_INPUT x : INT; END_VAR
VAR_OUTPUT high : INT; END_VAR
    high := x / 10;
    Split := x MOD 10;
END_FUNCTION
";

/// The program, with `prefix` written before each call statement.
fn main_source(prefix: &str) -> String {
    format!(
        "PROGRAM main
VAR
    count : INT;
    h : INT;
    i : INT;
END_VAR
    {prefix}RUN(count);
    {prefix}RUN(n := count);
    FOR i := 1 TO 3 DO
        {prefix}RUN(count);
    END_FOR;
    {prefix}Split(x := 47, high => h);
END_PROGRAM"
    )
}

/// Runs `main_source(prefix)` with `TC_UNIT` in the project `TcUnit`, and
/// returns `count` and `h`.
fn run(prefix: &str) -> [i32; 2] {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let lib_file = FileId::from_string("TcUnit/POUs.st");
    let lib = parse_program(TC_UNIT, &lib_file, &options).unwrap();
    let main = parse_program(
        &main_source(prefix),
        &FileId::from_string("main.st"),
        &options,
    )
    .unwrap();
    let mut files = LibraryFiles::new();
    files.insert(lib_file, "TcUnit");

    let (analyzed, context) = analyze_with_library_files(&[&main, &lib], &files, &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );

    let snapshot = Snapshot::run_analyzed(&analyzed, &context, &options);
    [
        snapshot.read_as::<i32>("count"),
        snapshot.read_as::<i32>("h"),
    ]
}

#[test]
fn end_to_end_when_call_statements_have_library_prefix_then_effects_kept() {
    assert_eq!(run("TcUnit."), [5, 4]);
}

#[test]
fn end_to_end_when_call_statements_have_library_prefix_then_runs_as_unprefixed() {
    assert_eq!(run("TcUnit."), run(""));
}
