//! Spec conformance tests for `REF=` binding a reference to the result of a
//! call (`r REF= fb.M()`), as TcUnit's `TEST` and `FB_AdsTestResultLogger`
//! bind the references `FB_TestSuite.AddTest` and
//! `FB_TestResults.GetTestSuiteResults` return.
//!
//! See `specs/design/reference-to-twincat.md`.

use ironplc_parser::options::{CompilerOptions, Dialect};
use spec_test_macro::spec_test;

use crate::spec_conformance::{compile_and_run_with, read_i32};

/// REQ-RTO-codegen-440: A `REFERENCE TO` variable bound with `REF=` to the
/// reference a call returns reads the referenced variable through a bare use
/// and writes it through a bare `:=`.
#[spec_test(REQ_RTO_codegen_440)]
fn codegen_spec_req_rto_440_ref_bind_to_call_result_then_reads_and_writes_target() {
    let source = "
TYPE RINT : REFERENCE TO INT; END_TYPE

FUNCTION Select : RINT
VAR_IN_OUT
    target : INT;
END_VAR
    Select REF= target;
END_FUNCTION

PROGRAM main
VAR
    count : INT := 7;
    r : REFERENCE TO INT;
    before : INT;
END_VAR
    r REF= Select(target := count);
    before := r;
    r := 9;
END_PROGRAM
";
    let (container, bufs) =
        compile_and_run_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert_eq!(read_i32(&container, &bufs, "before"), 7);
    assert_eq!(read_i32(&container, &bufs, "count"), 9);
}

/// REQ-RTO-codegen-442: A `REFERENCE TO` variable bound with `REF=` to the
/// result of a method returning a reference to its instance's field reads
/// the field.
#[spec_test(REQ_RTO_codegen_442)]
fn codegen_spec_req_rto_442_ref_bind_to_method_result_then_reads_field() {
    let source = "
TYPE RINT : REFERENCE TO INT; END_TYPE

FUNCTION_BLOCK FB_Results
VAR
    count : INT;
END_VAR
METHOD GetCount : RINT
    count := 7;
    GetCount REF= count;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    results : FB_Results;
    r : REFERENCE TO INT;
    n : INT;
END_VAR
    r REF= results.GetCount();
    n := r;
END_PROGRAM
";
    let (container, bufs) =
        compile_and_run_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert_eq!(read_i32(&container, &bufs, "n"), 7);
}

/// REQ-RTO-codegen-441: A method's result bound with `REF=` to the result of
/// the function block's own method, called by its bare name, gives the
/// caller the same reference.
#[spec_test(REQ_RTO_codegen_441)]
fn codegen_spec_req_rto_441_ref_bind_to_own_method_result_then_caller_gets_same_reference() {
    let source = "
TYPE RINT : REFERENCE TO INT; END_TYPE

FUNCTION_BLOCK FB_Suite
VAR
    found : INT;
END_VAR
METHOD GetByName : RINT
    found := 11;
    GetByName REF= found;
END_METHOD
METHOD Add : RINT
    Add REF= GetByName();
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    suite : FB_Suite;
    r : REFERENCE TO INT;
    n : INT;
END_VAR
    r REF= suite.Add();
    n := r;
END_PROGRAM
";
    let (container, bufs) =
        compile_and_run_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert_eq!(read_i32(&container, &bufs, "n"), 11);
}
