//! End-to-end tests of pointers and references declared directly as global
//! variables (`POINTER TO`, `REFERENCE TO` and `REF_TO` in `VAR_GLOBAL`),
//! reached from a program through `VAR_EXTERNAL`.
//!
//! Binding with `ADR` and `REF=` and reading and writing through them are
//! pinned by the spec conformance tests in
//! `codegen/src/spec_conformance_global_references.rs`; these cover the
//! declarations' initial values and qualifiers.

use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::assert_run_with;

/// `NULL` and `REF()` initial values need `allow_ref_to`, which the
/// `codesys` dialect enables alongside `POINTER TO` and `REFERENCE TO`.
fn codesys() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::Codesys)
}

/// A configuration with the configuration-level `globals` and resource-level
/// `resource_globals`, running `main` once.
fn configuration(globals: &str, resource_globals: &str) -> String {
    format!(
        "
CONFIGURATION C
{globals}
RESOURCE R ON PLC
{resource_globals}
TASK T(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM I WITH T : main;
END_RESOURCE
END_CONFIGURATION
"
    )
}

#[test]
fn end_to_end_when_global_pointer_initialized_with_ref_then_reads_target() {
    let source = configuration(
        "VAR_GLOBAL
  x : INT := 5;
  p : POINTER TO INT := REF(x);
END_VAR",
        "",
    ) + "
PROGRAM main
VAR_EXTERNAL
  p : POINTER TO INT;
END_VAR
VAR
  y : INT;
END_VAR
  y := p^;
END_PROGRAM
";
    assert_run_with::<i32>(&source, &codesys(), &[("y", 5)]);
}

#[test]
fn end_to_end_when_global_ref_to_initialized_with_ref_then_reads_target() {
    let source = configuration(
        "VAR_GLOBAL
  x : INT := 5;
  r : REF_TO INT := REF(x);
END_VAR",
        "",
    ) + "
PROGRAM main
VAR_EXTERNAL
  r : REF_TO INT;
END_VAR
VAR
  y : INT;
END_VAR
  y := r^;
END_PROGRAM
";
    assert_run_with::<i32>(&source, &codesys(), &[("y", 5)]);
}

#[test]
fn end_to_end_when_global_constant_pointer_is_null_then_compares_equal_to_null() {
    let source = configuration(
        "VAR_GLOBAL CONSTANT
  p : POINTER TO INT := NULL;
END_VAR",
        "",
    ) + "
PROGRAM main
VAR_EXTERNAL CONSTANT
  p : POINTER TO INT;
END_VAR
VAR
  isNull : BOOL;
END_VAR
  isNull := p = NULL;
END_PROGRAM
";
    assert_run_with::<i32>(&source, &codesys(), &[("isNull", 1)]);
}

#[test]
fn end_to_end_when_resource_retain_pointer_and_reference_then_reach_target() {
    let source = configuration(
        "",
        "VAR_GLOBAL RETAIN
  x : INT := 5;
  p : POINTER TO INT := REF(x);
  r : REFERENCE TO INT;
END_VAR",
    ) + "
PROGRAM main
VAR_EXTERNAL
  x : INT;
  p : POINTER TO INT;
  r : REFERENCE TO INT;
END_VAR
VAR
  y : INT;
  z : INT;
END_VAR
  y := p^;
  r REF= x;
  z := r + 1;
END_PROGRAM
";
    assert_run_with::<i32>(&source, &codesys(), &[("y", 5), ("z", 6)]);
}
