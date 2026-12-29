//! End-to-end tests for a whole structure or array copied into or out of a
//! structure or array field of a structure (`r.tl := q`, `q := r.br`)
//! (REQ-LOW-codegen-204).
//!
//! The field is a run of the structure's own region, so the copy must move
//! exactly that run: every test reads back through the source, the field and
//! a neighbouring field, since reading only the destination cannot tell a copy
//! from an alias or an over-copy.

use crate::common::assert_run;

/// The types the tests copy between: a structure whose fields are
/// structures, and one that holds it.
const RECT_TYPES: &str = "
TYPE
  POINT : STRUCT x : INT; y : INT; END_STRUCT;
  RECT : STRUCT tl : POINT; br : POINT; END_STRUCT;
  FRAME : STRUCT id : INT; r : RECT; END_STRUCT;
END_TYPE
";

// The reproducer of issue 2550: a structure assigned to a structure-typed
// field, which matiec runs to area = a * b.
#[test]
fn end_to_end_when_structure_assigned_to_structure_field_then_area_computed() {
    assert_run::<i32>(
        &format!(
            "{RECT_TYPES}
PROGRAM main
  VAR a : INT := 3; b : INT := 4; area : INT; p : POINT; q : POINT; r : RECT; END_VAR
  p.x := a;  p.y := b;
  q := p;
  r.tl := q;
  r.br.x := q.x + a;
  r.br.y := q.y + b;
  area := (r.br.x - r.tl.x) * (r.br.y - r.tl.y);
END_PROGRAM
"
        ),
        &[("area", 12)],
    );
}

// The field gets the source's values in storage of its own: a later store to
// either leaves the other as it was. The field is neither the first nor the
// last of its structure, and the copy leaves the fields on both sides of it
// untouched.
#[test]
fn end_to_end_when_structure_copied_into_field_then_no_alias_and_neighbours_unchanged() {
    assert_run::<i32>(
        &format!(
            "{RECT_TYPES}
PROGRAM main
  VAR q : POINT; f : FRAME; tlx : INT; tly : INT; qx : INT; id : INT; brx : INT; END_VAR
  f.id := 40;
  f.r.br.x := 50;
  q.x := 5;
  q.y := 6;
  f.r.tl := q;
  q.x := 7;
  f.r.tl.y := 8;
  tlx := f.r.tl.x;
  tly := f.r.tl.y;
  qx := q.x;
  id := f.id;
  brx := f.r.br.x;
END_PROGRAM
"
        ),
        &[("tlx", 5), ("tly", 8), ("qx", 7), ("id", 40), ("brx", 50)],
    );
}

// A field as the source of a copy into a whole variable.
#[test]
fn end_to_end_when_structure_field_copied_into_variable_then_variable_holds_values() {
    assert_run::<i32>(
        &format!(
            "{RECT_TYPES}
PROGRAM main
  VAR q : POINT; r : RECT; qx : INT; qy : INT; brx : INT; END_VAR
  r.br.x := 3;
  r.br.y := 4;
  q := r.br;
  r.br.x := 9;
  qx := q.x;
  qy := q.y;
  brx := r.br.x;
END_PROGRAM
"
        ),
        &[("qx", 3), ("qy", 4), ("brx", 9)],
    );
}

// A field copied to another field of the same structure: the source's offset
// is pushed before the destination's is put in the scratch slot.
#[test]
fn end_to_end_when_field_copied_to_sibling_field_then_both_hold_values() {
    assert_run::<i32>(
        &format!(
            "{RECT_TYPES}
PROGRAM main
  VAR r : RECT; tlx : INT; tly : INT; brx : INT; END_VAR
  r.br.x := 1;
  r.br.y := 2;
  r.tl := r.br;
  r.br.x := 10;
  tlx := r.tl.x;
  tly := r.tl.y;
  brx := r.br.x;
END_PROGRAM
"
        ),
        &[("tlx", 1), ("tly", 2), ("brx", 10)],
    );
}

// A field two structures deep, and a field holding structures copied whole
// between two structures.
#[test]
fn end_to_end_when_nested_fields_copied_then_values_reach_their_depth() {
    assert_run::<i32>(
        &format!(
            "{RECT_TYPES}
PROGRAM main
  VAR q : POINT; r : RECT; f : FRAME; g : FRAME; deep : INT; id : INT; whole : INT; END_VAR
  q.y := 21;
  f.id := 1;
  f.r.br := q;
  r.tl.x := 4;
  g.r := r;
  f.r.br.y := 0;
  deep := f.r.br.y;
  id := f.id;
  whole := g.r.tl.x;
END_PROGRAM
"
        ),
        &[("deep", 0), ("id", 1), ("whole", 4)],
    );
}

// An array field, in both directions.
e2e_i32!(
    end_to_end_when_array_copied_into_and_out_of_array_field_then_no_alias,
    "
TYPE BAG : STRUCT count : DINT; items : ARRAY[1..3] OF DINT; tail : DINT; END_STRUCT; END_TYPE

PROGRAM main
  VAR a : ARRAY[1..3] OF DINT; c : ARRAY[1..3] OF DINT; b : BAG;
      item : DINT; source : DINT; back : DINT; tail : DINT; END_VAR
  b.tail := 9;
  a[3] := 30;
  b.items := a;
  a[3] := 31;
  c := b.items;
  b.items[3] := 32;
  item := b.items[3];
  source := a[3];
  back := c[3];
  tail := b.tail;
END_PROGRAM
",
    &[("item", 32), ("source", 31), ("back", 30), ("tail", 9)],
);

// An array of strings field is sized by its strings, as a variable of its
// type is, so a copy from such a variable matches it.
e2e_i32!(
    end_to_end_when_string_array_copied_into_field_then_strings_copied,
    "
TYPE TAGS : STRUCT names : ARRAY[1..2] OF STRING[5]; n : DINT; END_STRUCT; END_TYPE

PROGRAM main
  VAR s : ARRAY[1..2] OF STRING[5]; t : TAGS; first : DINT; second : DINT; n : DINT; END_VAR
  t.n := 7;
  s[1] := 'abc';
  s[2] := 'wxyz';
  t.names := s;
  s[1] := 'z';
  first := LEN(t.names[1]);
  second := LEN(t.names[2]);
  n := t.n;
END_PROGRAM
",
    &[("first", 3), ("second", 4), ("n", 7)],
);

// The structure result of a function copied into a field.
#[test]
fn end_to_end_when_function_result_assigned_to_structure_field_then_field_holds_result() {
    assert_run::<i32>(
        &format!(
            "{RECT_TYPES}
FUNCTION MK : POINT
  VAR_INPUT x : INT; y : INT; END_VAR
  MK.x := x;
  MK.y := y;
END_FUNCTION

PROGRAM main
  VAR r : RECT; tlx : INT; tly : INT; brx : INT; END_VAR
  r.br.x := 5;
  r.tl := MK(x := 2, y := 3);
  tlx := r.tl.x;
  tly := r.tl.y;
  brx := r.br.x;
END_PROGRAM
"
        ),
        &[("tlx", 2), ("tly", 3), ("brx", 5)],
    );
}

// A field of a global reached through VAR_EXTERNAL, whose scratch slot is
// among the globals'.
#[test]
fn end_to_end_when_structure_copied_into_field_of_global_then_global_holds_values() {
    assert_run::<i32>(
        &format!(
            "{RECT_TYPES}
CONFIGURATION config
  VAR_GLOBAL g : RECT; END_VAR
  RESOURCE res ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM plc_task_instance WITH plc_task : main;
  END_RESOURCE
END_CONFIGURATION

PROGRAM main
  VAR_EXTERNAL g : RECT; END_VAR
  VAR q : POINT; gx : INT; qx : INT; END_VAR
  q.x := 6;
  g.br := q;
  q.x := 0;
  gx := g.br.x;
  qx := q.x;
END_PROGRAM
"
        ),
        &[("gx", 6), ("qx", 0)],
    );
}
