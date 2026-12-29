//! Spec conformance tests for a function or method whose return type is a
//! `POINTER TO` spelled in place (`METHOD M : POINTER TO INT`). The result is
//! the one reference type to its target, so it reuses the reference backend:
//! the caller reads and writes through it with `^`.
//!
//! See `specs/design/adr-and-pointer-to.md` and
//! `specs/design/reference-to-twincat.md`.

use ironplc_parser::options::{CompilerOptions, Dialect};
use spec_test_macro::spec_test;

use crate::spec_conformance::{compile_and_run_with, read_i32};

/// REQ-PTR-codegen-530: A method returning `POINTER TO INT` that returns
/// `ADR` of its instance's field gives the caller a pointer that reads the
/// field through `^`.
#[spec_test(REQ_PTR_codegen_530)]
fn codegen_spec_req_ptr_530_method_returns_pointer_to_field_then_deref_reads_field() {
    let source = "
FUNCTION_BLOCK FB_Counter
VAR
    tally : INT;
END_VAR
METHOD Total : POINTER TO INT
    tally := 7;
    Total := ADR(tally);
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    counter : FB_Counter;
    p : POINTER TO INT;
    n : INT;
END_VAR
    p := counter.Total();
    n := p^;
END_PROGRAM
";
    let (container, bufs) =
        compile_and_run_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert_eq!(read_i32(&container, &bufs, "n"), 7);
}

/// REQ-PTR-codegen-531: A function returning `POINTER TO INT` that returns
/// `ADR` of its `VAR_IN_OUT` gives the caller a pointer that reads and
/// writes the caller's variable through `^`.
#[spec_test(REQ_PTR_codegen_531)]
fn codegen_spec_req_ptr_531_function_returns_pointer_to_in_out_then_write_reaches_caller() {
    let source = "
FUNCTION Address : POINTER TO INT
VAR_IN_OUT
    target : INT;
END_VAR
    Address := ADR(target);
END_FUNCTION

PROGRAM main
VAR
    x : INT := 5;
    p : POINTER TO INT;
    before : INT;
END_VAR
    p := Address(target := x);
    before := p^;
    p^ := 42;
END_PROGRAM
";
    let (container, bufs) =
        compile_and_run_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert_eq!(read_i32(&container, &bufs, "before"), 5);
    assert_eq!(read_i32(&container, &bufs, "x"), 42);
}
