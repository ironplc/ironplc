//! Spec conformance tests for `POINTER TO` and `REFERENCE TO` global
//! variables (codegen-owned requirements): a program reaches a global
//! pointer or reference, through `VAR_EXTERNAL` or directly, binds it and
//! reads and writes through it. A reference a function block inherits is
//! covered here too: like a global, it is declared outside the body that
//! uses it.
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

/// REQ-RTO-codegen-511: A `REFERENCE TO` variable a function block inherits
/// reads and writes the referenced variable through its bare name, in the
/// body and in a method.
#[spec_test(REQ_RTO_codegen_511)]
fn codegen_spec_req_rto_511_inherited_reference_reads_and_writes_bound_variable() {
    let source = "
VAR_GLOBAL
  x : INT := 5;
END_VAR
FUNCTION_BLOCK Base
VAR
  r : REFERENCE TO INT;
END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK Middle EXTENDS Base
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Middle
VAR_OUTPUT
  inBody : INT;
  inMethod : INT;
END_VAR
METHOD Double
  inMethod := r * 2;
  r := inMethod;
END_METHOD
  r REF= x;
  inBody := r + 1;
  r := 10;
  Double();
END_FUNCTION_BLOCK

PROGRAM main
VAR
  d : Derived;
  inBody : INT;
  inMethod : INT;
END_VAR
  d(inBody => inBody, inMethod => inMethod);
END_PROGRAM
";
    let (container, bufs) =
        compile_and_run_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert_eq!(read_i32(&container, &bufs, "inBody"), 6);
    assert_eq!(read_i32(&container, &bufs, "inMethod"), 20);
    assert_eq!(read_i32(&container, &bufs, "x"), 20);
}

/// REQ-RTO-codegen-512: A global `REFERENCE TO` variable used without a
/// `VAR_EXTERNAL` reads and writes the referenced variable through its bare
/// name.
#[spec_test(REQ_RTO_codegen_512)]
fn codegen_spec_req_rto_512_global_reference_without_external_reads_and_writes() {
    let source = "
VAR_GLOBAL
  r : REFERENCE TO INT;
  x : INT := 5;
END_VAR
PROGRAM main
VAR
  before : INT;
END_VAR
  r REF= x;
  before := r + 1;
  r := 7;
END_PROGRAM
";
    let (container, bufs) =
        compile_and_run_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert_eq!(read_i32(&container, &bufs, "before"), 6);
    assert_eq!(read_i32(&container, &bufs, "x"), 7);
}
