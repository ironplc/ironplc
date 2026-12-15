//! Spec conformance tests for `POINTER TO` and `REFERENCE TO` global
//! variables (codegen-owned requirements): a program reaches a global
//! pointer or reference through `VAR_EXTERNAL`, binds it and reads and
//! writes through it.
//!
//! Each test is annotated with `#[spec_test(REQ_..._codegen_NNN)]`, which adds
//! `#[test]` and references a build-script-generated constant so the test
//! fails to compile if the requirement is removed from the spec. The
//! `all_spec_requirements_have_tests` meta-test in `spec_conformance` asserts
//! every codegen-owned requirement has a test.
//!
//! See `specs/design/adr-and-pointer-to.md` and
//! `specs/design/reference-to-twincat.md`.

use ironplc_parser::options::{CompilerOptions, Dialect};
use spec_test_macro::spec_test;

use crate::spec_conformance::{compile_and_run_with, read_i32};

/// REQ-PTR-codegen-520: A global `POINTER TO` variable bound with `ADR` by a
/// program reads and writes the addressed global through `^`.
#[spec_test(REQ_PTR_codegen_520)]
fn codegen_spec_req_ptr_520_global_pointer_reads_and_writes_through_caret() {
    let source = "
CONFIGURATION C
VAR_GLOBAL
  p : POINTER TO INT;
  x : INT := 5;
END_VAR
RESOURCE R ON PLC
TASK T(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM I WITH T : main;
END_RESOURCE
END_CONFIGURATION

PROGRAM main
VAR_EXTERNAL
  p : POINTER TO INT;
  x : INT;
END_VAR
VAR
  before : INT;
END_VAR
  p := ADR(x);
  before := p^;
  p^ := 7;
END_PROGRAM
";
    let (container, bufs) =
        compile_and_run_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert_eq!(read_i32(&container, &bufs, "before"), 5);
    assert_eq!(read_i32(&container, &bufs, "x"), 7);
}

/// REQ-RTO-codegen-430: A global `REFERENCE TO` variable bound with `REF=` by
/// a program reads and writes the bound global.
#[spec_test(REQ_RTO_codegen_430)]
fn codegen_spec_req_rto_430_global_reference_reads_and_writes_bound_variable() {
    let source = "
CONFIGURATION C
VAR_GLOBAL
  r : REFERENCE TO INT;
  x : INT := 5;
END_VAR
RESOURCE R ON PLC
TASK T(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM I WITH T : main;
END_RESOURCE
END_CONFIGURATION

PROGRAM main
VAR_EXTERNAL
  r : REFERENCE TO INT;
  x : INT;
END_VAR
VAR
  before : INT;
END_VAR
  r REF= x;
  before := r;
  r := 7;
END_PROGRAM
";
    let (container, bufs) =
        compile_and_run_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert_eq!(read_i32(&container, &bufs, "before"), 5);
    assert_eq!(read_i32(&container, &bufs, "x"), 7);
}
