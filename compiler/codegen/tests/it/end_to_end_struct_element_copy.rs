//! End-to-end tests for a whole structure or array copied into or out of an
//! element of an array of structures, or a structure or array field of one
//! (`arr[i] := one`, `one := arr[i]`, `arr[i].tl := q`) (REQ-LOW-codegen-205).
//!
//! An element is a run of the array's slots at the position its subscripts
//! give, so every test reads back through the source, the element and a
//! neighbouring element or field: reading only the destination cannot tell
//! a copy from an alias, a copy to the wrong element, or an over-copy.

use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::common::{assert_run, Snapshot};

/// The types the tests copy between: a structure of two fields, so that an
/// element takes more than one slot, and a structure whose fields are
/// structures.
const TYPES: &str = "
TYPE
  ITEM : STRUCT a : DINT; b : DINT; END_STRUCT;
  POINT : STRUCT x : INT; y : INT; END_STRUCT;
  RECT : STRUCT tl : POINT; br : POINT; END_STRUCT;
  HOLDER : STRUCT id : DINT; items : ARRAY[1..3] OF ITEM; tail : DINT; END_STRUCT;
END_TYPE
";

// The reproducer of issue 1471: a structure assigned to a whole element of an
// array of structures, at a literal subscript and at one computed at run
// time. The element gets the source's values in storage of its own, and the
// elements on either side are untouched.
#[test]
fn end_to_end_when_structure_assigned_to_element_then_element_holds_values() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
PROGRAM main
  VAR arr : ARRAY[1..3] OF ITEM; one : ITEM; i : DINT := 2;
      a1 : DINT; b1 : DINT; a2 : DINT; b2 : DINT; a3 : DINT; a : DINT; END_VAR
  arr[3].a := 30;
  one.a := 7;
  one.b := 8;
  arr[1] := one;
  one.a := 9;
  arr[i] := one;
  one.a := 0;
  arr[2].b := 80;
  a1 := arr[1].a;
  b1 := arr[1].b;
  a2 := arr[2].a;
  b2 := arr[2].b;
  a3 := arr[3].a;
  a := one.a;
END_PROGRAM
"
        ),
        &[
            ("a1", 7),
            ("b1", 8),
            ("a2", 9),
            ("b2", 80),
            ("a3", 30),
            ("a", 0),
        ],
    );
}

// An element as the source of a copy, and one element copied to another.
#[test]
fn end_to_end_when_element_copied_out_and_to_element_then_values_move() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
PROGRAM main
  VAR arr : ARRAY[1..3] OF ITEM; one : ITEM; i : DINT := 3;
      a : DINT; b : DINT; a1 : DINT; a3 : DINT; END_VAR
  arr[3].a := 5;
  arr[3].b := 6;
  one := arr[i];
  arr[1] := arr[3];
  arr[3].a := 50;
  a := one.a;
  b := one.b;
  a1 := arr[1].a;
  a3 := arr[3].a;
END_PROGRAM
"
        ),
        &[("a", 5), ("b", 6), ("a1", 5), ("a3", 50)],
    );
}

// A structure field of an element, in both directions.
#[test]
fn end_to_end_when_structure_copied_into_and_out_of_element_field_then_values_move() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
PROGRAM main
  VAR rs : ARRAY[0..2] OF RECT; q : POINT; p : POINT; i : DINT := 1;
      brx : INT; bry : INT; tlx : INT; px : INT; next : INT; END_VAR
  rs[1].tl.x := 4;
  rs[2].tl.x := 40;
  q.x := 3;
  q.y := 9;
  rs[i].br := q;
  p := rs[i].tl;
  q.x := 0;
  brx := rs[1].br.x;
  bry := rs[1].br.y;
  tlx := rs[1].tl.x;
  px := p.x;
  next := rs[2].tl.x;
END_PROGRAM
"
        ),
        &[("brx", 3), ("bry", 9), ("tlx", 4), ("px", 4), ("next", 40)],
    );
}

// An element of a two-dimensional array, whose position counts both
// subscripts.
#[test]
fn end_to_end_when_structure_assigned_to_element_of_2d_array_then_that_element_holds_values() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
PROGRAM main
  VAR grid : ARRAY[1..2, 1..3] OF ITEM; one : ITEM; i : DINT := 2; j : DINT := 1;
      hit : DINT; before : DINT; after : DINT; END_VAR
  one.b := 12;
  grid[i, j] := one;
  hit := grid[2, 1].b;
  before := grid[1, 3].b;
  after := grid[2, 2].b;
END_PROGRAM
"
        ),
        &[("hit", 12), ("before", 0), ("after", 0)],
    );
}

// An element of an array of structures that is a field of a structure: the
// structure's fields on either side of the array are untouched.
#[test]
fn end_to_end_when_structure_assigned_to_element_of_array_field_then_neighbours_unchanged() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
PROGRAM main
  VAR h : HOLDER; one : ITEM; out : ITEM; i : DINT := 3;
      id : DINT; tail : DINT; a : DINT; b2 : DINT; oa : DINT; END_VAR
  h.id := 1;
  h.tail := 99;
  h.items[2].b := 22;
  one.a := 33;
  h.items[i] := one;
  out := h.items[3];
  id := h.id;
  tail := h.tail;
  a := h.items[3].a;
  b2 := h.items[2].b;
  oa := out.a;
END_PROGRAM
"
        ),
        &[("id", 1), ("tail", 99), ("a", 33), ("b2", 22), ("oa", 33)],
    );
}

// The structure result of a function copied into an element.
#[test]
fn end_to_end_when_function_result_assigned_to_element_then_element_holds_result() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION MK : ITEM
  VAR_INPUT a : DINT; END_VAR
  MK.a := a;
  MK.b := a + 1;
END_FUNCTION

PROGRAM main
  VAR arr : ARRAY[1..3] OF ITEM; i : DINT := 2; a : DINT; b : DINT; END_VAR
  arr[i] := MK(a := 4);
  a := arr[2].a;
  b := arr[2].b;
END_PROGRAM
"
        ),
        &[("a", 4), ("b", 5)],
    );
}

// A STRING field of the element is copied with it.
#[test]
fn end_to_end_when_structure_with_string_assigned_to_element_then_string_copied() {
    assert_run::<i32>(
        "
TYPE TAG : STRUCT code : STRING[6]; n : DINT; END_STRUCT; END_TYPE

PROGRAM main
  VAR tags : ARRAY[1..2] OF TAG; one : TAG; i : DINT := 2; len2 : DINT; len1 : DINT; n : DINT; END_VAR
  one.code := 'abcd';
  one.n := 3;
  tags[i] := one;
  one.code := 'z';
  len2 := LEN(tags[2].code);
  len1 := LEN(tags[1].code);
  n := tags[2].n;
END_PROGRAM
",
        &[("len2", 4), ("len1", 0), ("n", 3)],
    );
}

// An element of a global array of structures reached through VAR_EXTERNAL,
// whose scratch slot is among the globals'.
#[test]
fn end_to_end_when_structure_assigned_to_element_of_global_then_global_holds_values() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
CONFIGURATION config
  VAR_GLOBAL g : ARRAY[1..2] OF ITEM; END_VAR
  RESOURCE res ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM plc_task_instance WITH plc_task : main;
  END_RESOURCE
END_CONFIGURATION

PROGRAM main
  VAR_EXTERNAL g : ARRAY[1..2] OF ITEM; END_VAR
  VAR one : ITEM; i : DINT := 2; ga : DINT; END_VAR
  one.a := 6;
  g[i] := one;
  ga := g[2].a;
END_PROGRAM
"
        ),
        &[("ga", 6)],
    );
}

// A subscript outside the array traps as a subscript out of bounds does
// (REQ-LOW-codegen-099), before the copy moves anything, whether the element
// is the copy's destination or its source, and whether the array is a
// variable or a field of a structure, which bounds it by the array's own
// length, not the structure's. The string `next` is laid out
// right after the array, where element 4 would start, so a copy into element
// 4 that went ahead would overwrite it.
#[rstest]
#[case::destination("arr[i] := one;")]
#[case::source("one := arr[i];")]
#[case::array_field_destination("h.items[i] := one;")]
fn end_to_end_when_element_subscript_out_of_bounds_then_traps_before_copy(#[case] statement: &str) {
    let source = format!(
        "{TYPES}
PROGRAM main
  VAR arr : ARRAY[1..3] OF ITEM; next : STRING[8] := 'keep'; one : ITEM; i : DINT := 4;
      h : HOLDER; before : BOOL; after : BOOL; END_VAR
  one.a := 1;
  before := TRUE;
  {statement}
  after := TRUE;
END_PROGRAM
"
    );
    let (snapshot, fault) = Snapshot::try_run(&source, &CompilerOptions::default());
    assert_eq!(fault.map(|fault| fault.trap.v_code()), Some("V4005"));
    assert_eq!(snapshot.read_as::<i32>("before"), 1);
    assert_eq!(snapshot.read_as::<i32>("after"), 0);
    assert_eq!(snapshot.read("next"), "keep");
}
