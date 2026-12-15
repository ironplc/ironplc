//! End-to-end tests for the bounds of an array that a structure, or an
//! element of an array of structures, holds: `p.arr[j]`, `items[i].tail`,
//! `items[i].values[j]` and `recs[i].m[j][k]`.
//!
//! Such an array shares the slots of the variable that holds it, alongside
//! the variable's other fields, so a position past the end of the array
//! still lies in the variable. An `Index` traps when its position lies
//! outside its own array (REQ-LOW-codegen-099), so every subscript below is
//! one that lands on a neighbouring field or element inside the variable,
//! which a check against the whole variable would let through.

use ironplc_parser::options::CompilerOptions;
use ironplc_vm::error::Trap;
use rstest::rstest;

use crate::common::{assert_run, Snapshot};

/// The types the tests index through: an array of arrays held by a
/// structure, an array field with a field after it, a structure that holds
/// such a structure, and a structure whose array of structures has a field
/// after it.
const TYPES: &str = "
TYPE
  Row : ARRAY[1..3] OF DINT;
  Rec : STRUCT m : ARRAY[1..2] OF Row; END_STRUCT;
  Item : STRUCT values : ARRAY[1..2] OF DINT; tail : DINT; END_STRUCT;
  Pair : STRUCT arr : ARRAY[1..2] OF DINT; tail : DINT; END_STRUCT;
  Outer : STRUCT inner : Pair; END_STRUCT;
  Holder : STRUCT items : ARRAY[1..2] OF Item; after : DINT; END_STRUCT;
END_TYPE
";

// A subscript outside the array it indexes traps, reading or writing, and no
// statement after it runs. The trap reports the position in that array and
// that array's own length, not the variable's. The first case is the
// reported reproducer: `m` has two rows, so `recs[1].m[3][1]` is past its
// end, where `recs[2].m[1][1]` is.
#[rstest]
#[case::array_of_arrays_field_read("x := recs[1].m[j][1];", 6, 6)]
#[case::array_of_arrays_field_write("recs[1].m[j][1] := 7;", 6, 6)]
#[case::element_array_field_read("x := items[1].values[j];", 2, 2)]
#[case::element_array_field_write("items[1].values[j] := 7;", 2, 2)]
#[case::element_array_field_below_read("x := items[2].values[k];", -1, 2)]
#[case::structure_array_field_read("x := p.arr[j];", 2, 2)]
#[case::structure_array_field_write("p.arr[j] := 7;", 2, 2)]
#[case::nested_structure_array_field_read("x := o.inner.arr[j];", 2, 2)]
#[case::nested_structure_array_field_write("o.inner.arr[j] := 7;", 2, 2)]
// An element of an array of structures counts its position in slots, three
// to an `Item`, so element 3 starts at slot 6 of 6.
#[case::array_field_element_read("x := h.items[i].tail;", 6, 6)]
#[case::array_field_element_write("h.items[i].tail := 7;", 6, 6)]
fn end_to_end_when_held_array_subscript_out_of_bounds_then_traps(
    #[case] statement: &str,
    #[case] index: i32,
    #[case] length: u32,
) {
    let source = format!(
        "{TYPES}
PROGRAM main
  VAR recs : ARRAY[1..2] OF Rec; items : ARRAY[1..2] OF Item; p : Pair;
      o : Outer; h : Holder; i : DINT := 3; j : DINT := 3; k : DINT := 0;
      x : DINT; before : BOOL; after : BOOL; END_VAR
  recs[2].m[1][1] := 7;
  before := TRUE;
  {statement}
  after := TRUE;
END_PROGRAM
"
    );
    let (snapshot, fault) = Snapshot::try_run(&source, &CompilerOptions::default());

    let trap = fault.expect("expected an out-of-bounds trap").trap;
    assert_eq!(trap.v_code(), "V4005");
    assert!(
        matches!(
            trap,
            Trap::ArrayIndexOutOfBounds { index: i, total_elements: n, .. }
                if i == index && n == length
        ),
        "got {trap:?}"
    );
    assert_eq!(snapshot.read_as::<i32>("before"), 1);
    assert_eq!(snapshot.read_as::<i32>("after"), 0);
    assert_eq!(snapshot.read_as::<i32>("x"), 0);
}

// The last element of each array, at subscripts computed at run time, is in
// it: the check on each array admits its upper bound, and each element is
// its own storage, distinct from the field after the array.
#[test]
fn end_to_end_when_held_array_subscript_at_upper_bound_then_reads_back() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
PROGRAM main
  VAR recs : ARRAY[1..2] OF Rec; items : ARRAY[1..2] OF Item; p : Pair;
      o : Outer; h : Holder; i : DINT := 2; j : DINT := 2; k : DINT := 3;
      a : DINT; b : DINT; c : DINT; d : DINT; e : DINT; END_VAR
  recs[i].m[j][k] := 23;
  items[i].values[j] := 22;
  items[i].tail := 99;
  p.arr[j] := 12;
  p.tail := 98;
  o.inner.arr[j] := 32;
  o.inner.tail := 97;
  h.items[i].tail := 42;
  h.after := 96;
  a := recs[2].m[2][3];
  b := items[2].values[2];
  c := p.arr[2];
  d := o.inner.arr[2];
  e := h.items[2].tail;
END_PROGRAM
"
        ),
        &[("a", 23), ("b", 22), ("c", 12), ("d", 32), ("e", 42)],
    );
}

// An array of arrays that an element holds is checked as the array it
// flattens to (REQ-LOW-codegen-215), as one that a variable is: a position
// past the end of one of its inner arrays, still inside it, selects the next
// inner array's element, and only one past the end of the whole field array
// traps.
#[test]
fn end_to_end_when_held_array_of_arrays_inner_past_end_then_reads_next_row() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
PROGRAM main
  VAR recs : ARRAY[1..2] OF Rec; k : DINT := 4; a : DINT; END_VAR
  recs[1].m[2][1] := 7;
  a := recs[1].m[1][k];
END_PROGRAM
"
        ),
        &[("a", 7)],
    );
}
