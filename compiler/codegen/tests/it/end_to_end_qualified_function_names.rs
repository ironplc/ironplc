//! End-to-end test for function calls written with a library prefix
//! (`--allow-qualified-names`): `Lib.F(args)` calls the function `F` the
//! library declares, so a program that writes the prefix runs as one that
//! does not, wherever the call is.

use ironplc_analyzer::{stages::analyze_with_library_files, LibraryFiles};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;

use crate::common::Snapshot;

/// What the project `AstroLib`, loaded alongside the program, declares.
/// `Scaled` is called only through the prefix, and calls `Offset` itself.
const ASTRO_LIB: &str = "
FUNCTION Offset : LREAL
VAR_INPUT x : LREAL; END_VAR
Offset := x + 0.5;
END_FUNCTION

FUNCTION Scaled : LREAL
VAR_INPUT x : LREAL; factor : LREAL; END_VAR
Scaled := Offset(x) * factor;
END_FUNCTION
";

/// The program, with `prefix` written before each call of a library
/// function.
fn main_source(prefix: &str) -> String {
    format!(
        "PROGRAM main
VAR
    direct : LREAL;
    named_argument : LREAL;
    positional_argument : LREAL;
    operand : LREAL;
END_VAR
direct := {prefix}Scaled(x := 2.0, factor := 3.0);
named_argument := {prefix}Scaled(x := {prefix}Offset(x := 1.0), factor := 2.0);
positional_argument := {prefix}Scaled({prefix}Offset(1.0), 2.0);
operand := 1.0 + {prefix}Offset(4.0);
END_PROGRAM"
    )
}

/// Runs `main_source(prefix)`, analyzed after the library so that the
/// program comes first in the sources, and returns its variables' values.
fn run(prefix: &str) -> [f64; 4] {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let lib_file = FileId::from_string("AstroLib/POUs.st");
    let lib = parse_program(ASTRO_LIB, &lib_file, &options).unwrap();
    let main = parse_program(
        &main_source(prefix),
        &FileId::from_string("main.st"),
        &options,
    )
    .unwrap();
    let mut files = LibraryFiles::new();
    files.insert(lib_file, "AstroLib");

    let (analyzed, context) = analyze_with_library_files(&[&main, &lib], &files, &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );

    let snapshot = Snapshot::run_analyzed(&analyzed, &context, &options);
    [
        snapshot.read_as::<f64>("direct"),
        snapshot.read_as::<f64>("named_argument"),
        snapshot.read_as::<f64>("positional_argument"),
        snapshot.read_as::<f64>("operand"),
    ]
}

#[test]
fn end_to_end_when_calls_have_library_prefix_then_values_computed() {
    assert_eq!(run("AstroLib."), [7.5, 4.0, 4.0, 5.5]);
}

#[test]
fn end_to_end_when_calls_have_library_prefix_then_runs_as_unprefixed() {
    assert_eq!(run("AstroLib."), run(""));
}
