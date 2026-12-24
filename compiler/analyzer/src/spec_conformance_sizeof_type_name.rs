//! Spec conformance tests for `SIZEOF` of an elementary type's name
//! (analyzer-owned requirements).
//!
//! See `specs/design/adr-and-pointer-to.md`.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

use crate::stages::analyze;

const SIZEOF_BOOL: &str = "PROGRAM main VAR n : DINT; END_VAR n := SIZEOF(BOOL); END_PROGRAM";

/// The problem codes of analyzing `program` with `allow_sizeof`.
fn analyze_codes(program: &str, allow_sizeof: bool) -> Vec<String> {
    let options = CompilerOptions {
        allow_sizeof,
        ..CompilerOptions::default()
    };
    let library = parse_program(program, &FileId::default(), &options).unwrap();
    let (_library, context) = analyze(&[&library], &options).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|d| d.code.clone())
        .collect()
}

/// REQ-PTR-analyzer-420
#[spec_test(REQ_PTR_analyzer_420)]
fn analyze_when_sizeof_type_name_and_flag_then_ok() {
    assert!(analyze_codes(SIZEOF_BOOL, true).is_empty());
}

/// REQ-PTR-analyzer-421
#[spec_test(REQ_PTR_analyzer_421)]
fn analyze_when_sizeof_type_name_and_no_flag_then_undeclared_function() {
    assert_eq!(
        analyze_codes(SIZEOF_BOOL, false),
        [Problem::FunctionCallUndeclared.code()]
    );
}

/// REQ-PTR-analyzer-422: the parameter has the very type named, which a
/// type's name is still not a value of.
#[spec_test(REQ_PTR_analyzer_422)]
fn analyze_when_type_name_passed_to_declared_sizeof_then_argument_mismatch() {
    let source = format!(
        "FUNCTION SIZEOF : DINT VAR_INPUT x : BOOL; END_VAR SIZEOF := 7; END_FUNCTION
         {SIZEOF_BOOL}"
    );
    assert_eq!(
        analyze_codes(&source, false),
        [Problem::FunctionCallArgTypeMismatch.code()]
    );
}
