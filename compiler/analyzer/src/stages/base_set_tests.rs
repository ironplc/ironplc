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

/// with `iec61131-3-ed2`, `LEN` names its input `IN`.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_004)]
fn analyze_when_ed2_base_set_and_len_of_in_then_ok() {
    let codes = analysis_codes(
        &string_program("n := LEN(IN := s);"),
        &CompilerOptions::default(),
    );
    assert!(codes.is_empty(), "{codes:?}");
}

/// with `iec61131-3-ed2`, `LEN` has no input `STR`.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_004)]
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

/// with `iec61131-3-ed2`, `CONCAT` is extensible.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_004)]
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

/// with `iec61131-3-ed2`, a program may declare
/// `ATAN2` and `CTU_INT`.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_005)]
fn analyze_when_ed2_base_set_and_declares_atan2_and_ctu_int_then_ok() {
    let codes = analysis_codes(DECLARES_EDITION_3_NAMES, &CompilerOptions::default());
    assert!(codes.is_empty(), "{codes:?}");
}

/// with `iec61131-3-ed2`, `ATAN2` and `CTU_INT` are
/// undeclared.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_005)]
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

/// The `rusty` base set has Edition 3's names.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_023)]
fn analyze_when_rusty_profile_and_uses_atan2_and_ctu_int_then_ok() {
    let codes = analysis_codes(
        USES_EDITION_3_NAMES,
        &CompilerOptions::from_profile(Profile::Rusty),
    );
    assert!(codes.is_empty(), "{codes:?}");
}

/// with `iec61131-3-ed3`, `ATAN2` and `CTU_INT` are
/// declared.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_005)]
fn analyze_when_ed3_base_set_and_uses_atan2_and_ctu_int_then_ok() {
    let codes = analysis_codes(
        USES_EDITION_3_NAMES,
        &with_edition_3_names(CompilerOptions::default()),
    );
    assert!(codes.is_empty(), "{codes:?}");
}

fn twincat() -> CompilerOptions {
    CompilerOptions::from_profile(ironplc_parser::options::Profile::TwinCat)
}

/// with `twincat`, `TRUNC` takes a `REAL` and returns
/// a `DINT`.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_022)]
fn analyze_when_twincat_and_trunc_of_real_then_dint() {
    let ok = "PROGRAM main VAR d : DINT; r : REAL; END_VAR d := TRUNC(r); END_PROGRAM";
    assert!(analysis_codes(ok, &twincat()).is_empty());

    let int_result = "PROGRAM main VAR i : INT; r : REAL; END_VAR i := TRUNC(r); END_PROGRAM";
    assert_eq!(
        analysis_codes(int_result, &twincat()),
        [code(Problem::FunctionCallReturnTypeMismatch)]
    );

    let lreal_input = "PROGRAM main VAR d : DINT; r : LREAL; END_VAR d := TRUNC(r); END_PROGRAM";
    assert_eq!(
        analysis_codes(lreal_input, &twincat()),
        [code(Problem::FunctionCallArgTypeMismatch)]
    );
}

/// with `twincat`, `EXPT` returns `LREAL`, an integer
/// argument converts to it, and a bit string argument is an error.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_022)]
fn analyze_when_twincat_and_expt_then_lreal() {
    let ints = "PROGRAM main VAR x : LREAL; a, b : INT; END_VAR x := EXPT(a, b); END_PROGRAM";
    assert!(analysis_codes(ints, &twincat()).is_empty());

    let int_result = "PROGRAM main VAR i, a, b : INT; END_VAR i := EXPT(a, b); END_PROGRAM";
    assert_eq!(
        analysis_codes(int_result, &twincat()),
        [code(Problem::FunctionCallReturnTypeMismatch)]
    );

    let word = "PROGRAM main VAR x : LREAL; w : WORD; END_VAR x := EXPT(w, 2); END_PROGRAM";
    assert_eq!(
        analysis_codes(word, &twincat()),
        [code(Problem::FunctionCallArgTypeMismatch)]
    );
}

/// Under the IEC base sets, `TRUNC` and `EXPT` keep IEC 61131-3's
/// declarations: `TRUNC` of an `LREAL` and `EXPT` of `INT`s returning `INT`.
#[test]
fn analyze_when_ed2_and_trunc_and_expt_then_iec_declarations() {
    let program = "PROGRAM main VAR i, a, b : INT; d : DINT; r : LREAL; END_VAR \
                   d := TRUNC(r); i := EXPT(a, b); END_PROGRAM";
    assert!(analysis_codes(program, &CompilerOptions::default()).is_empty());
}

fn rusty() -> CompilerOptions {
    CompilerOptions::from_profile(Profile::Rusty)
}

/// With `rusty`, the conversions of a date or time to a
/// number and the BCD conversions are undeclared.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_023)]
fn analyze_when_rusty_and_calls_name_rusty_lacks_then_p4017() {
    for program in [
        "PROGRAM main VAR t : TIME; d : DINT; END_VAR d := TIME_TO_DINT(t); END_PROGRAM",
        "PROGRAM main VAR w : DWORD; d : DT; END_VAR d := DWORD_TO_DT(w); END_PROGRAM",
        "PROGRAM main VAR b : BYTE; u : USINT; END_VAR u := BCD_TO_INT(b); END_PROGRAM",
    ] {
        assert_eq!(
            analysis_codes(program, &rusty()),
            [code(Problem::FunctionCallUndeclared)],
            "{program}"
        );
    }
}

/// With `rusty`, `TRUNC` takes a `REAL` or an `LREAL`
/// and returns a `DINT`.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_024)]
fn analyze_when_rusty_and_trunc_then_dint() {
    for real in ["REAL", "LREAL"] {
        let to_dint =
            format!("PROGRAM main VAR d : DINT; r : {real}; END_VAR d := TRUNC(r); END_PROGRAM");
        let codes = analysis_codes(&to_dint, &rusty());
        assert!(codes.is_empty(), "{real}: {codes:?}");
    }

    let to_int = "PROGRAM main VAR i : INT; r : REAL; END_VAR i := TRUNC(r); END_PROGRAM";
    assert_eq!(
        analysis_codes(to_int, &rusty()),
        [code(Problem::FunctionCallReturnTypeMismatch)]
    );
}

/// With `oip`, a conversion between a calendar type and a number, and a name
/// OIP does not list, are undeclared, while its operators still work.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_027)]
fn analyze_when_oip_and_calls_name_oip_lacks_then_p4017() {
    let oip = CompilerOptions::from_profile(Profile::Oip);
    for program in [
        "PROGRAM main VAR d : DATE; n : DINT; END_VAR n := DATE_TO_DINT(d); END_PROGRAM",
        "PROGRAM main VAR n : UDINT; t : TOD; END_VAR t := UDINT_TO_TOD(n); END_PROGRAM",
        "PROGRAM main VAR a : REAL; END_VAR a := ATAN2(a, a); END_PROGRAM",
    ] {
        assert_eq!(
            analysis_codes(program, &oip),
            [code(Problem::FunctionCallUndeclared)],
            "{program}"
        );
    }
    let operators = "PROGRAM main VAR w : WORD; b : BOOL; i : INT; END_VAR \
                     w := (w AND 255) OR (w XOR 1); b := NOT (b); i := i MOD 3; END_PROGRAM";
    let codes = analysis_codes(operators, &oip);
    assert!(codes.is_empty(), "{codes:?}");
}

/// A program that calls `TIME()`.
const CALLS_TIME: &str = "PROGRAM main VAR t : TIME; END_VAR t := TIME(); END_PROGRAM";

/// The function users declared before the base sets had `TIME`.
const DECLARES_TIME: &str = "FUNCTION TIME : TIME TIME := __SYSTEM_UP_TIME; END_FUNCTION";

/// With a vendor's profile, `TIME()` is declared.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_025)]
fn analyze_when_vendor_profile_and_time_called_then_ok() {
    for profile in [Profile::Codesys, Profile::TwinCat, Profile::Rusty] {
        let codes = analysis_codes(CALLS_TIME, &CompilerOptions::from_profile(profile));
        assert!(codes.is_empty(), "{profile}: {codes:?}");
    }
}

/// With an IEC base set, `TIME()` is undeclared, and a program may declare it.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_025)]
fn analyze_when_iec_base_set_and_time_called_then_program_declares_it() {
    let options = CompilerOptions {
        allow_time_as_function_name: true,
        allow_system_uptime_global: true,
        ..CompilerOptions::default()
    };
    assert_eq!(
        analysis_codes(CALLS_TIME, &options),
        [code(Problem::FunctionCallUndeclared)]
    );
    let both = format!("{DECLARES_TIME} {CALLS_TIME}");
    let codes = analysis_codes(&both, &options);
    assert!(codes.is_empty(), "{codes:?}");
}

/// With a vendor's profile, a program's own `TIME` is a duplicate.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_025)]
fn analyze_when_vendor_profile_and_time_declared_then_p4016() {
    for profile in [Profile::Codesys, Profile::TwinCat, Profile::Rusty] {
        assert_eq!(
            analysis_codes(DECLARES_TIME, &CompilerOptions::from_profile(profile)),
            [code(Problem::FunctionDeclNameDuplicated)],
            "{profile}"
        );
    }
}
