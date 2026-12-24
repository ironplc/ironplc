//! `ATAN2` is a standard function only with a base set of Edition 3, as
//! IEC 61131-3 Edition 3 adds it and Edition 2 does not (REQ-AT-analyzer-001 and
//! REQ-AT-analyzer-002).

use crate::test_helpers::{analysis_codes, with_edition_3_names};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

/// A program's own `ATAN2`, whose inputs `Y` and `X` the standard function
/// does not have, and a call to it by those names.
const DECLARES_ATAN2: &str = "
FUNCTION ATAN2 : LREAL
VAR_INPUT y : LREAL; x : LREAL; END_VAR
ATAN2 := y;
END_FUNCTION

PROGRAM main
VAR r : LREAL; END_VAR
r := ATAN2(y := 1.0, x := 2.0);
END_PROGRAM";

/// A call to `ATAN2` in a program that declares none.
const CALLS_ATAN2: &str = "
PROGRAM main
VAR r : LREAL; a : LREAL := 1.0; b : LREAL := 2.0; END_VAR
r := ATAN2(a, b);
END_PROGRAM";

fn atan2() -> CompilerOptions {
    with_edition_3_names(CompilerOptions::default())
}

fn code(problem: Problem) -> String {
    problem.code().to_string()
}

#[spec_test(REQ_AT_analyzer_001)]
#[test]
fn analyze_when_declares_atan2_with_ed2_base_set_then_ok() {
    assert!(analysis_codes(DECLARES_ATAN2, &CompilerOptions::default()).is_empty());
}

#[spec_test(REQ_AT_analyzer_001)]
#[test]
fn analyze_when_calls_atan2_with_ed2_base_set_then_p4017() {
    assert_eq!(
        analysis_codes(CALLS_ATAN2, &CompilerOptions::default()),
        vec![code(Problem::FunctionCallUndeclared)]
    );
}

#[spec_test(REQ_AT_analyzer_002)]
#[test]
fn analyze_when_calls_atan2_with_ed3_base_set_then_ok() {
    assert!(analysis_codes(CALLS_ATAN2, &atan2()).is_empty());
}

#[spec_test(REQ_AT_analyzer_002)]
#[test]
fn analyze_when_declares_atan2_with_ed3_base_set_then_p4016() {
    assert!(analysis_codes(DECLARES_ATAN2, &atan2())
        .contains(&code(Problem::FunctionDeclNameDuplicated)));
}
