//! End-to-end tests for the starting values of a function block's structure
//! and array fields, and of the fields of an instance another instance
//! holds, which `init` stores through the instances that hold them
//! (REQ-LOW-codegen-227).
//!
//! Each test declares two instances, and changes or reads one of them only,
//! which shows each starts with a run of its own.

use ironplc_parser::options::CompilerOptions;
use spec_test_macro::spec_test;

use crate::common::{assert_run, assert_run_near};

// Integer literals stand for LREAL elements, and the instance the body
// changes does not change the other.
#[spec_test(REQ_IV_codegen_042)]
fn end_to_end_when_block_array_field_has_starting_value_then_each_instance_starts_at_it() {
    assert_run_near::<f64>(
        "
FUNCTION_BLOCK FB_T
  VAR_INPUT k : INT; END_VAR
  VAR_OUTPUT o : LREAL; END_VAR
  VAR a : ARRAY[1..3] OF LREAL := [0, 1.5, -2]; END_VAR
  a[k] := a[k] + 10.0;
  o := a[1] + a[2] * 10.0 + a[3] * 100.0;
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_T; g : FB_T; r1 : LREAL; r2 : LREAL; END_VAR
  f(k := 1);
  g(k := 3);
  r1 := f.o;
  r2 := g.o;
END_PROGRAM
",
        1e-9,
        &[("r1", -175.0), ("r2", 815.0)],
    );
}

// A constant table, a repetition and a partial initializer, read by
// subscript as a lookup table is.
#[test]
fn end_to_end_when_block_constant_array_field_has_starting_value_then_body_reads_it() {
    assert_run::<i32>(
        "
FUNCTION_BLOCK FB_T
  VAR_INPUT i : INT; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR CONSTANT
    t : ARRAY[1..6] OF DINT := [7, 2(-3), 9];
  END_VAR
  o := t[i];
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_T; g : FB_T; r1 : DINT; r2 : DINT; r3 : DINT; r4 : DINT; END_VAR
  f(i := 1);
  r1 := f.o;
  f(i := 3);
  r2 := f.o;
  g(i := 4);
  r3 := g.o;
  g(i := 6);
  r4 := g.o;
END_PROGRAM
",
        &[("r1", 7), ("r2", -3), ("r3", 9), ("r4", 0)],
    );
}

// A two-dimensional array field starts at the values listed row by row.
#[test]
fn end_to_end_when_block_two_dimensional_array_field_has_starting_value_then_starts_at_it() {
    assert_run::<i32>(
        "
FUNCTION_BLOCK FB_T
  VAR_OUTPUT o : DINT; END_VAR
  VAR m : ARRAY[0..1, 0..2] OF DINT := [1, 2, 3, 4, 5, 6]; END_VAR
  o := m[0, 2] * 10 + m[1, 0];
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_T; r : DINT; END_VAR
  f();
  r := f.o;
END_PROGRAM
",
        &[("r", 34)],
    );
}

// A structure field starts at its type's defaults with the declaration's
// initializer applied over them, an array field of the structure included,
// and so does an element of an array of structures.
#[spec_test(REQ_IV_codegen_042)]
fn end_to_end_when_block_structure_field_has_starting_value_then_starts_at_it() {
    assert_run::<i32>(
        "
TYPE P : STRUCT x : DINT := 3; y : DINT; v : ARRAY[1..2] OF DINT := [5, 6]; END_STRUCT; END_TYPE

FUNCTION_BLOCK FB_T
  VAR_OUTPUT o : DINT; e : DINT; END_VAR
  VAR
    s : P := (y := 40, v := [7, 8]);
    ps : ARRAY[1..2] OF P := [(x := 100), (y := 200)];
  END_VAR
  o := s.x + s.y + s.v[1] * 100 + s.v[2] * 1000;
  e := ps[1].x + ps[2].y + ps[2].v[2];
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_T; r : DINT; q : DINT; END_VAR
  f();
  r := f.o;
  q := f.e;
END_PROGRAM
",
        &[("r", 8743), ("q", 306)],
    );
}

// An array input and an array output start at their values, and an input
// the call does not bind keeps its value.
#[test]
fn end_to_end_when_block_array_input_and_output_have_starting_values_then_start_at_them() {
    assert_run::<i32>(
        "
FUNCTION_BLOCK FB_T
  VAR_INPUT w : ARRAY[1..2] OF DINT := [3, 4]; END_VAR
  VAR_OUTPUT o : DINT; oa : ARRAY[1..2] OF DINT := [50, 60]; END_VAR
  o := w[1] * 10 + w[2] + oa[2];
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_T; r : DINT; END_VAR
  f();
  r := f.o;
END_PROGRAM
",
        &[("r", 94)],
    );
}

// An instance's member initializer gives an array field values over the
// block's own.
#[spec_test(REQ_IV_codegen_042)]
fn end_to_end_when_instance_initializer_sets_array_field_then_instance_starts_at_it() {
    assert_run::<i32>(
        "
FUNCTION_BLOCK FB_T
  VAR_OUTPUT o : DINT; END_VAR
  VAR a : ARRAY[1..2] OF DINT := [1, 2]; END_VAR
  o := a[1] * 10 + a[2];
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_T := (a := [7, 9]); g : FB_T; r1 : DINT; r2 : DINT; END_VAR
  f();
  g();
  r1 := f.o;
  r2 := g.o;
END_PROGRAM
",
        &[("r1", 79), ("r2", 12)],
    );
}

// An instance held two levels down starts at its block's values, a scalar
// and an array alike, and an instance one level down at its own; the two
// outer instances each hold their own.
#[spec_test(REQ_IV_codegen_043)]
fn end_to_end_when_held_instances_have_starting_values_then_each_starts_at_them() {
    assert_run::<i32>(
        "
FUNCTION_BLOCK FB_IN
  VAR_INPUT k : DINT; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR x : DINT := 5; t : ARRAY[1..3] OF DINT := [10, 20, 30]; END_VAR
  t[2] := t[2] + k;
  o := x + t[1] + t[2] + t[3];
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_MID
  VAR_INPUT k : DINT; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR i : FB_IN; y : DINT := 100; END_VAR
  i(k := k);
  o := i.o + y;
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_OUT
  VAR_INPUT k : DINT; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR m : FB_MID; n : FB_IN; END_VAR
  m(k := k);
  n(k := 0);
  o := m.o * 1000 + n.o;
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_OUT; g : FB_OUT; r1 : DINT; r2 : DINT; END_VAR
  f(k := 1);
  f(k := 1);
  g(k := 7);
  r1 := f.o;
  r2 := g.o;
END_PROGRAM
",
        &[("r1", 167065), ("r2", 172065)],
    );
}

// The library this was written for declares its tables in `VAR CONSTANT`
// and holds the block in other blocks, as a TwinCAT project does.
#[test]
fn end_to_end_when_held_block_has_constant_tables_then_outer_block_reads_them() {
    let options = CompilerOptions::from_dialect(ironplc_parser::options::Dialect::TwinCat);
    crate::common::assert_run_with::<i32>(
        "
FUNCTION_BLOCK FB_TABLE
  VAR_INPUT i : INT; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR CONSTANT
    n : INT := 3;
    a : ARRAY[1..3] OF DINT := [4, 5, 6];
    b : ARRAY[1..3] OF DINT := [-1, 0, 1];
  END_VAR
  o := a[i] * b[n + 1 - i];
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_USER
  VAR_OUTPUT o : DINT; END_VAR
  VAR t : FB_TABLE; END_VAR
  t(i := 1);
  o := t.o;
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_USER; r : DINT; END_VAR
  f();
  r := f.o;
END_PROGRAM
",
        &options,
        &[("r", 4)],
    );
}
