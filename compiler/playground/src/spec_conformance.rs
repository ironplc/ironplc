//! Spec conformance tests for compatibility libraries and base sets
//! (playground-owned requirements).
//!
//! The `all_spec_requirements_have_tests` meta-test asserts every
//! playground-owned requirement has a test here.
//!
//! See `specs/design/compatibility-libraries.md` and
//! `specs/design/base-sets-and-library-definitions.md`.

use serde_json::Value;
use spec_test_macro::spec_test;

#[test]
fn all_spec_requirements_have_tests() {
    assert!(
        crate::spec_requirements::UNTESTED.is_empty(),
        "Requirements in spec with no conformance test: {:?}",
        crate::spec_requirements::UNTESTED
    );
}

/// A user POU that uses `PI`, the constant `Tc2_System` provides. Standing
/// alone the name is undefined; it resolves only when the library is activated.
const PI_PROGRAM: &str = "PROGRAM main
VAR
    d2r : LREAL := PI / 180.0;
END_VAR
END_PROGRAM";

/// The plain-text `Tc2_System` library file, as served alongside the app and
/// fetched by the browser. Injecting it activates the library.
const TC2_SYSTEM_ST: &str =
    "VAR_GLOBAL CONSTANT PI : LREAL := 3.1415926535897932384626433832795; END_VAR";

fn compile_ok(source: &str, libraries: &str) -> bool {
    let json = crate::compile(source, "", "", libraries);
    let value: Value = serde_json::from_str(&json).unwrap();
    value["ok"] == Value::Bool(true)
}

/// REQ-CL-playground-001: The playground activates a library by loading it from
/// the plain-text library files served alongside the app.
#[spec_test(REQ_CL_playground_001)]
fn playground_spec_req_cl_001_activates_library_from_served_files() {
    // With no library activated, `PI` is undefined and the compile fails.
    assert!(
        !compile_ok(PI_PROGRAM, ""),
        "PI must be undefined when no library is loaded"
    );

    // Loading the served library file (as the browser would, passing its
    // name, path and text) activates the library: `PI` resolves, folds at
    // compile time, and the same source compiles.
    let libraries = serde_json::json!([{
        "name": "Tc2_System",
        "path": "libs/Tc2_System/1.0.0/Tc2_System.st",
        "source": TC2_SYSTEM_ST,
    }])
    .to_string();
    assert!(
        compile_ok(PI_PROGRAM, &libraries),
        "loading the served library file must make PI resolve"
    );
}

/// A program that calls `LEN` under its `Tc2_Standard` input name, which the
/// `twincat` base set has only when `Tc2_Standard` is activated.
const LEN_PROGRAM: &str = "PROGRAM main
VAR
    s : STRING := 'SUSI';
    n : INT;
END_VAR
    n := LEN(STR := s);
END_PROGRAM";

fn compile_with_selection_ok(source: &str, selection: &str) -> bool {
    let json = crate::compile(source, selection, "", "");
    let value: Value = serde_json::from_str(&json).unwrap();
    value["ok"] == Value::Bool(true)
}

/// The playground compiles with the base set its
/// caller names, or the one its profile selects, and activates `Tc2_Standard`
/// when its caller names it.
#[spec_test_macro::spec_test(REQ_BSD_playground_001)]
fn playground_spec_req_bsd_001_selects_base_set_and_activates_definition() {
    // The twincat profile's base set has no LEN without Tc2_Standard.
    assert!(!compile_with_selection_ok(
        LEN_PROGRAM,
        r#"{"profile": "twincat"}"#
    ));
    // Activating Tc2_Standard declares LEN with its STR input.
    assert!(compile_with_selection_ok(
        LEN_PROGRAM,
        r#"{"profile": "twincat", "libraries": ["Tc2_Standard"]}"#
    ));
    // The base set the caller names replaces the profile's: Edition 2's LEN
    // takes IN, not STR, so the vendor input name is rejected.
    assert!(!compile_with_selection_ok(
        LEN_PROGRAM,
        r#"{"profile": "twincat", "base_set": "iec61131-3-ed2"}"#
    ));
    assert!(compile_with_selection_ok(
        &LEN_PROGRAM.replace("STR :=", "IN :="),
        r#"{"profile": "twincat", "base_set": "iec61131-3-ed2"}"#
    ));
}
