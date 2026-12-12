//! End-to-end tests for the structure and array fields of a function block,
//! which each instance keeps in a run of the data region of its own
//! (REQ-LOW-codegen-219, ADR-0068): the block's body and methods read and
//! write them, and a caller, a call and a copy of a whole instance copy into
//! and out of them by value (REQ-LOW-codegen-220).
//!
//! Each test that writes through one instance reads another of the same
//! block too, which shows the instances do not share a run, and calls the
//! block more than once, which shows a field keeps its value between calls.

use ironplc_parser::options::CompilerOptions;

use crate::common::{assert_run, assert_run_near, assert_run_with};

/// The types the tests declare.
const TYPES: &str = "
TYPE
  P : STRUCT a : DINT; b : DINT; END_STRUCT;
  Q : STRUCT p : P; v : ARRAY[1..2] OF DINT; END_STRUCT;
END_TYPE
";

// The body writes an element of its array field and reads it back, and each
// instance keeps its own array from call to call.
#[test]
fn end_to_end_when_block_writes_array_field_then_each_instance_keeps_its_own() {
    assert_run::<i32>(
        "
FUNCTION_BLOCK FB_X
  VAR_INPUT k : DINT; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR d : ARRAY[0..2] OF DINT; END_VAR
  d[1] := d[1] + k;
  d[2] := d[1] * 2;
  o := d[1] * 100 + d[2];
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_X; g : FB_X; r1 : DINT; r2 : DINT; r3 : DINT; END_VAR
  f(k := 1);
  g(k := 5);
  f(k := 2);
  r1 := f.o;
  r2 := g.o;
  g(k := 1);
  r3 := g.o;
END_PROGRAM
",
        &[("r1", 306), ("r2", 510), ("r3", 612)],
    );
}

// An array of LREAL field and a two-dimensional array field, written from
// the results of functions, as a block that computes a rotation does.
#[test]
fn end_to_end_when_block_writes_real_and_two_dimensional_array_fields_then_reads_them() {
    assert_run_near::<f64>(
        "
FUNCTION_BLOCK FB_ROT
  VAR_INPUT a : LREAL; END_VAR
  VAR_OUTPUT s : LREAL; t : LREAL; END_VAR
  VAR x : ARRAY[0..2] OF LREAL; rot : ARRAY[0..2, 0..2] OF LREAL; i : INT; j : INT; END_VAR
  x[0] := COS(a) * COS(a);
  x[1] := SIN(a);
  FOR i := 0 TO 2 DO
    FOR j := 0 TO 2 DO
      rot[i, j] := INT_TO_LREAL(i * 3 + j);
    END_FOR;
  END_FOR;
  s := x[0] + x[1];
  t := rot[2, 1] + rot[1, 2];
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB_ROT; s : LREAL; t : LREAL; END_VAR
  f(a := 0.0);
  s := f.s;
  t := f.t;
END_PROGRAM
",
        1e-9,
        &[("s", 1.0), ("t", 12.0)],
    );
}

// The body writes a field of its structure field and a field of the
// structure inside it, and a caller copies the whole structure out.
#[test]
fn end_to_end_when_block_writes_structure_field_then_caller_copies_it_out() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION_BLOCK FB
  VAR_INPUT x : DINT; END_VAR
  VAR_OUTPUT p : P; END_VAR
  VAR q : Q; END_VAR
  p.a := p.a + x;
  p.b := x;
  q.p.b := q.p.b + 1;
  q.v[2] := q.v[2] + 10;
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB; g : FB; r : P; s : P; ra : DINT; rb : DINT; sa : DINT; END_VAR
  f(x := 1);
  f(x := 2);
  g(x := 7);
  r := f.p;
  f(x := 4, p => s);
  ra := r.a;
  rb := r.b;
  sa := s.a;
END_PROGRAM
"
        ),
        &[("ra", 3), ("rb", 2), ("sa", 7)],
    );
}

// A caller copies a structure into the field, by an assignment and as an
// input of a call, and the copy is the field's own: a later change to the
// source leaves it as it was.
#[test]
fn end_to_end_when_caller_copies_into_structure_field_then_field_is_a_copy() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION_BLOCK FB
  VAR_INPUT p : P; END_VAR
  VAR_OUTPUT s : DINT; END_VAR
  p.a := p.a + 1;
  s := p.a * 10 + p.b;
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB; g : FB; q : P := (a := 1, b := 2); r1 : DINT; r2 : DINT; r3 : DINT;
      qa : DINT; END_VAR
  f.p := q;
  q.a := 50;
  f();
  r1 := f.s;
  g(p := q);
  q.b := 9;
  g();
  r2 := g.s;
  f();
  r3 := f.s;
  qa := q.a;
END_PROGRAM
"
        ),
        &[("r1", 22), ("r2", 522), ("r3", 32), ("qa", 50)],
    );
}

// A copy of a whole instance copies the array its field holds, into the
// destination's own: a later call of the source leaves the copy as it was.
#[test]
fn end_to_end_when_instance_copied_then_array_field_copied_by_value() {
    assert_run::<i32>(
        "
FUNCTION_BLOCK FB
  VAR_INPUT k : DINT; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR d : ARRAY[1..3] OF DINT; END_VAR
  d[2] := d[2] + k;
  o := d[2];
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB; g : FB; r1 : DINT; r2 : DINT; END_VAR
  f(k := 4);
  g := f;
  f(k := 100);
  g(k := 1);
  r1 := f.o;
  r2 := g.o;
END_PROGRAM
",
        &[("r1", 104), ("r2", 5)],
    );
}

// A copy of an instance into a field that holds one copies the array a field
// of that instance holds, and one out of it copies it back.
#[test]
fn end_to_end_when_held_instance_copied_then_its_array_field_copied_by_value() {
    assert_run::<i32>(
        "
FUNCTION_BLOCK INNER
  VAR_INPUT k : DINT; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR d : ARRAY[1..2] OF DINT; END_VAR
  d[1] := d[1] + k;
  o := d[1];
END_FUNCTION_BLOCK

FUNCTION_BLOCK OUTER
  VAR_OUTPUT ob : INNER; END_VAR
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : INNER; g : OUTER; h : INNER; r1 : DINT; r2 : DINT; END_VAR
  f(k := 3);
  g.ob := f;
  f(k := 10);
  h := g.ob;
  h(k := 1);
  r1 := f.o;
  r2 := h.o;
END_PROGRAM
",
        &[("r1", 13), ("r2", 4)],
    );
}

// A method reads and writes the block's array field, and copies the block's
// structure field into a structure of its own.
#[test]
fn end_to_end_when_method_reaches_block_aggregate_fields_then_reads_and_writes_them() {
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };
    assert_run_with::<i32>(
        &format!(
            "{TYPES}
FUNCTION_BLOCK FB
  VAR d : ARRAY[1..2] OF DINT; fp : P; END_VAR
  METHOD M : DINT
    VAR_INPUT k : DINT; END_VAR
    VAR lp : P; END_VAR
    d[1] := d[1] + k;
    fp.a := d[1];
    lp := fp;
    fp.a := 0;
    M := lp.a;
  END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB; g : FB; r1 : DINT; r2 : DINT; END_VAR
  r1 := f.M(k := 2);
  r1 := f.M(k := 3);
  r2 := g.M(k := 7);
END_PROGRAM
"
        ),
        &options,
        &[("r1", 5), ("r2", 7)],
    );
}

// A structure field of an instance is passed as a structure input of a
// function, which works on a copy of it.
#[test]
fn end_to_end_when_block_structure_field_passed_to_function_then_function_reads_it() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION F : DINT
  VAR_INPUT q : P; END_VAR
  q.a := q.a + 1;
  F := q.a * 10 + q.b;
END_FUNCTION

FUNCTION_BLOCK B
  VAR_INPUT p : P; END_VAR
END_FUNCTION_BLOCK

PROGRAM main
  VAR g : B; q : P := (a := 1, b := 2); r1 : DINT; r2 : DINT; END_VAR
  g(p := q);
  r1 := F(q := g.p);
  r2 := F(q := g.p);
END_PROGRAM
"
        ),
        &[("r1", 22), ("r2", 22)],
    );
}

// An array of structures field takes a copy of a structure into an element
// and a write to a field of one.
#[test]
fn end_to_end_when_block_writes_array_of_structures_field_then_reads_it() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION_BLOCK FB
  VAR_INPUT k : DINT; r : P; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR ps : ARRAY[1..2] OF P; END_VAR
  ps[k] := r;
  ps[2].b := ps[2].b + ps[k].a;
  o := ps[2].b;
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB; g : FB; q : P := (a := 3, b := 4); r1 : DINT; r2 : DINT; END_VAR
  f(k := 1, r := q);
  f(k := 1, r := q);
  g(k := 2, r := q);
  r1 := f.o;
  r2 := g.o;
END_PROGRAM
"
        ),
        &[("r1", 6), ("r2", 7)],
    );
}
