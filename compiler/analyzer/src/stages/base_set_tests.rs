//! What a program may call and declare follows the selected base set
//! (`specs/design/base-sets-and-library-definitions.md`).
//!
//! The design is not yet listed in this crate's build script, so these tests
//! name the requirements they cover in comments.

use crate::test_helpers::{analysis_codes, with_edition_3_names};
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_problems::Problem;

fn code(problem: Problem) -> String {
    problem.code().to_string()
}

/// A program whose body is `body`, with the string variables `s`, `a`, `b`
/// and `c`, the integer `n` and the string result `r`.
fn string_program(body: &str) -> String {
    format!(
        "PROGRAM main
VAR s, a, b, c, r : STRING; n : INT; END_VAR
{body}
END_PROGRAM"
    )
}

/// REQ-BSD-analyzer-004: with `iec61131-3-ed2`, `LEN` names its input `IN`.
#[test]
fn analyze_when_ed2_base_set_and_len_of_in_then_ok() {
    let codes = analysis_codes(
        &string_program("n := LEN(IN := s);"),
        &CompilerOptions::default(),
    );
    assert!(codes.is_empty(), "{codes:?}");
}

/// REQ-BSD-analyzer-004: with `iec61131-3-ed2`, `LEN` has no input `STR`.
#[test]
fn analyze_when_ed2_base_set_and_len_of_str_then_p4023() {
    let codes = analysis_codes(
        &string_program("n := LEN(STR := s);"),
        &CompilerOptions::default(),
    );
    assert!(
        codes.contains(&code(Problem::FunctionCallNamedArgUndeclared)),
        "{codes:?}"
    );
}

/// REQ-BSD-analyzer-004: with `iec61131-3-ed2`, `CONCAT` is extensible.
#[test]
fn analyze_when_ed2_base_set_and_concat_of_three_then_ok() {
    let codes = analysis_codes(
        &string_program("r := CONCAT(a, b, c);"),
        &CompilerOptions::default(),
    );
    assert!(codes.is_empty(), "{codes:?}");
}

/// A program that declares its own `ATAN2` and `CTU_INT` and uses both.
const DECLARES_EDITION_3_NAMES: &str = "
FUNCTION ATAN2 : REAL
VAR_INPUT y : REAL; END_VAR
ATAN2 := y;
END_FUNCTION

FUNCTION_BLOCK CTU_INT
VAR_INPUT go : BOOL; END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR r : REAL; c : CTU_INT; END_VAR
r := ATAN2(y := 1.0);
c(go := TRUE);
END_PROGRAM";

/// A program that uses `ATAN2` and `CTU_INT` without declaring them.
const USES_EDITION_3_NAMES: &str = "
PROGRAM main
VAR r : REAL; c : CTU_INT; END_VAR
r := ATAN2(1.0, 2.0);
c(CU := TRUE, PV := 1);
END_PROGRAM";

/// REQ-BSD-analyzer-005: with `iec61131-3-ed2`, a program may declare
/// `ATAN2` and `CTU_INT`.
#[test]
fn analyze_when_ed2_base_set_and_declares_atan2_and_ctu_int_then_ok() {
    let codes = analysis_codes(DECLARES_EDITION_3_NAMES, &CompilerOptions::default());
    assert!(codes.is_empty(), "{codes:?}");
}

/// REQ-BSD-analyzer-005: with `iec61131-3-ed2`, `ATAN2` and `CTU_INT` are
/// undeclared.
#[test]
fn analyze_when_ed2_base_set_and_uses_atan2_and_ctu_int_then_undeclared() {
    let codes = analysis_codes(USES_EDITION_3_NAMES, &CompilerOptions::default());
    assert!(
        codes.contains(&code(Problem::FunctionCallUndeclared)),
        "{codes:?}"
    );
    assert!(
        codes.contains(&code(Problem::UndeclaredUnknownType)),
        "{codes:?}"
    );
}

/// The `rusty` profile selects `iec61131-3-ed3`, so both names are declared.
#[test]
fn analyze_when_rusty_profile_and_uses_atan2_and_ctu_int_then_ok() {
    let codes = analysis_codes(
        USES_EDITION_3_NAMES,
        &CompilerOptions::from_profile(Profile::Rusty),
    );
    assert!(codes.is_empty(), "{codes:?}");
}

/// REQ-BSD-analyzer-005: with `iec61131-3-ed3`, `ATAN2` and `CTU_INT` are
/// declared.
#[test]
fn analyze_when_ed3_base_set_and_uses_atan2_and_ctu_int_then_ok() {
    let codes = analysis_codes(
        USES_EDITION_3_NAMES,
        &with_edition_3_names(CompilerOptions::default()),
    );
    assert!(codes.is_empty(), "{codes:?}");
}
