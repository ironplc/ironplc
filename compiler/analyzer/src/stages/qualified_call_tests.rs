//! A call written with a library prefix (`Lib.F(args)`) is a dependency of
//! its caller as the unprefixed call is, although the parser reads it as a
//! method call (REQ-CL-analyzer-013).

use crate::stages::analyze;
use ironplc_dsl::core::{FileId, Id};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// REQ-CL-analyzer-013: A prefixed call makes the function reachable and
/// closes a recursive cycle as the unprefixed call does.
#[spec_test(REQ_CL_analyzer_013)]
fn analyze_when_function_called_only_with_prefix_then_reachable() {
    let program = "
FUNCTION Called : LREAL
VAR_INPUT a : LREAL; END_VAR
Called := a;
END_FUNCTION
FUNCTION Unused : LREAL
Unused := 0.0;
END_FUNCTION
PROGRAM main
VAR x : LREAL; END_VAR
x := Lib.Called(1.0);
END_PROGRAM";
    let library = parse_program(program, &FileId::default(), &twincat()).unwrap();

    let (_library, context) = analyze(&[&library], &twincat()).unwrap();

    assert!(context.reachable().contains(&Id::from("Called")));
    assert!(!context.reachable().contains(&Id::from("Unused")));
}

#[test]
fn analyze_when_prefixed_call_closes_recursive_cycle_then_p4005() {
    let program = "
FUNCTION A : LREAL
VAR_INPUT x : LREAL; END_VAR
A := Lib.B(x);
END_FUNCTION
FUNCTION B : LREAL
VAR_INPUT x : LREAL; END_VAR
B := A(x);
END_FUNCTION
PROGRAM main
VAR y : LREAL; END_VAR
y := A(1.0);
END_PROGRAM";
    let library = parse_program(program, &FileId::default(), &twincat()).unwrap();

    let diagnostics = analyze(&[&library], &twincat()).unwrap_err();

    let codes: Vec<_> = diagnostics.iter().map(|d| d.code.clone()).collect();
    assert_eq!(codes, [Problem::RecursiveCycle.code()]);
}
