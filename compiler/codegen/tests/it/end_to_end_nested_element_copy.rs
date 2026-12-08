//! End-to-end tests for a whole array or structure copied into or out of one
//! reached through more than one array: an inner array of an array of arrays
//! that an element of an array of structures holds (`recs[i].m[j] := row`),
//! and an element of an array of structures that an element of another holds
//! (`qs[i].ps[j] := p`) (REQ-LOW-codegen-217).
//!
//! The variable whose region holds the outer array holds the inner one too,
//! so the value is a run of that region at the offset both arrays'
//! subscripts give. Each test reads back through the source, the
//! destination and its neighbours: reading only the destination cannot tell
//! a copy from an alias, a copy to the wrong place, or an over-copy.

use ironplc_parser::options::CompilerOptions;
use ironplc_vm::error::Trap;
use rstest::rstest;

use crate::common::{assert_run, Snapshot};

/// An array of structures whose elements hold an array of arrays between
/// two other fields, so that a copy to the wrong offset or of the wrong
/// size changes a field it should leave alone.
const RECS: &str = "
TYPE
  Row : ARRAY[1..3] OF DINT;
  Rec : STRUCT n : DINT; m : ARRAY[1..2] OF Row; k : DINT; END_STRUCT;
END_TYPE
";

// The second case of issue 2752: an inner array of the array of arrays an
// element holds, copied in from a variable, copied to another such inner
// array of another element, and copied out, at subscripts computed at run
// time.
#[test]
fn end_to_end_when_inner_array_of_element_copied_in_out_and_between_then_values_move() {
    assert_run::<i32>(
        &format!(
            "{RECS}
PROGRAM main
  VAR recs : ARRAY[1..2] OF Rec; row : Row; back : Row; i : DINT := 2; j : DINT := 1;
      a : DINT; b : DINT; c : DINT; d : DINT; e : DINT; f : DINT; g : DINT; h : DINT; END_VAR
  recs[2].n := 20; recs[2].k := 29; recs[1].k := 19;
  row[1] := 1; row[2] := 2; row[3] := 3;
  recs[i].m[j] := row;
  row[2] := 200;
  recs[1].m[2] := recs[i].m[j];
  recs[1].m[2][3] := 33;
  back := recs[1].m[2];
  a := recs[2].m[1][2];
  b := recs[1].m[2][1];
  c := back[3];
  d := back[2];
  e := recs[2].m[2][1] + recs[1].m[1][3];
  f := recs[2].n;
  g := recs[2].k;
  h := recs[1].k;
END_PROGRAM
"
        ),
        &[
            ("a", 2),
            ("b", 1),
            ("c", 33),
            ("d", 2),
            ("e", 0),
            ("f", 20),
            ("g", 29),
            ("h", 19),
        ],
    );
}

// The same copies when the array of structures is itself a field of a
// structure: its offset in the structure is added to both arrays' offsets.
#[test]
fn end_to_end_when_inner_array_of_element_of_structure_field_copied_then_values_move() {
    assert_run::<i32>(
        &format!(
            "{RECS}
TYPE
  Holder : STRUCT id : DINT; recs : ARRAY[1..2] OF Rec; tail : DINT; END_STRUCT;
END_TYPE
PROGRAM main
  VAR h : Holder; row : Row; back : Row; i : DINT := 2; j : DINT := 2;
      a : DINT; b : DINT; c : DINT; d : DINT; END_VAR
  h.id := 5; h.tail := 6;
  row[1] := 7; row[3] := 9;
  h.recs[i].m[j] := row;
  back := h.recs[2].m[2];
  a := h.recs[2].m[2][3];
  b := back[1];
  c := h.recs[2].m[1][1] + h.recs[1].m[2][1] + h.recs[2].k;
  d := h.id * 10 + h.tail;
END_PROGRAM
"
        ),
        &[("a", 9), ("b", 7), ("c", 0), ("d", 56)],
    );
}

// An element of an array of structures that an element of another holds,
// and a structure field of one, copied into and out of. A field of such an
// element is not read in place, so the elements are read back through
// copies of the whole outer elements.
#[test]
fn end_to_end_when_element_of_element_copied_then_values_move() {
    assert_run::<i32>(
        "
TYPE
  Pt : STRUCT x : DINT; y : DINT; END_STRUCT;
  P : STRUCT a : DINT; pt : Pt; END_STRUCT;
  Q : STRUCT n : DINT; ps : ARRAY[1..2] OF P; END_STRUCT;
END_TYPE
PROGRAM main
  VAR qs : ARRAY[1..2] OF Q; q : Q; p : P; back : P; t : Pt; i : DINT := 2; j : DINT := 1;
      a : DINT; b : DINT; c : DINT; d : DINT; e : DINT; END_VAR
  qs[2].n := 4;
  p.a := 1; p.pt.x := 2; p.pt.y := 3;
  qs[i].ps[j] := p;
  p.a := 100;
  t.x := 8; t.y := 9;
  qs[1].ps[2].pt := t;
  back := qs[i].ps[j];
  a := back.a * 100 + back.pt.x * 10 + back.pt.y;
  q := qs[1];
  b := q.ps[2].pt.x * 10 + q.ps[2].pt.y;
  c := q.ps[2].a + q.ps[1].pt.y;
  q := qs[2];
  d := q.n * 1000 + q.ps[1].a * 10 + q.ps[2].pt.x;
  e := p.a;
END_PROGRAM
",
        &[("a", 123), ("b", 89), ("c", 0), ("d", 4010), ("e", 100)],
    );
}

// An inner array of STRING of the array of arrays an element holds: the run
// of the field's strings, one after another, in the element.
#[test]
fn end_to_end_when_inner_array_of_strings_of_element_copied_then_strings_move() {
    assert_run::<i32>(
        "
TYPE
  Names : ARRAY[1..2] OF STRING[4];
  Rec : STRUCT n : DINT; nn : ARRAY[1..2] OF Names; k : DINT; END_STRUCT;
END_TYPE
PROGRAM main
  VAR recs : ARRAY[1..2] OF Rec; one : Names; two : Names; back : Names; i : DINT := 2;
      first : BOOL; second : BOOL; kept : BOOL; END_VAR
  recs[2].k := 7;
  one[1] := 'ab'; one[2] := 'cde';
  two[1] := 'f'; two[2] := 'ghij';
  recs[i].nn[1] := one;
  recs[i].nn[2] := two;
  back := recs[i].nn[1];
  first := back[1] = 'ab' AND back[2] = 'cde';
  back := recs[2].nn[2];
  second := back[1] = 'f' AND back[2] = 'ghij';
  kept := recs[2].k = 7 AND recs[2].n = 0;
END_PROGRAM
",
        &[("first", 1), ("second", 1), ("kept", 1)],
    );
}

// Each array's subscripts are checked against that array, as each `Index`
// is, before the copy moves anything: `m[3]` traps although the position it
// gives lies inside `recs`, in the next element, and so does a subscript
// past the end of `recs` itself. `after` is never set, and the variable laid
// out right after the array keeps its value.
#[rstest]
#[case::inner_destination("recs[1].m[j] := row;", 6, 6)]
#[case::inner_source("row := recs[1].m[j];", 6, 6)]
#[case::outer_destination("recs[i].m[1] := row;", 16, 16)]
fn end_to_end_when_subscript_outside_its_array_then_traps_before_copy(
    #[case] statement: &str,
    #[case] position: i32,
    #[case] total: u32,
) {
    let source = format!(
        "{RECS}
PROGRAM main
  VAR recs : ARRAY[1..2] OF Rec; next : DINT := 5; row : Row; i : DINT := 3; j : DINT := 3;
      after : BOOL; END_VAR
  row[1] := 1;
  {statement}
  after := TRUE;
END_PROGRAM
"
    );
    let (snapshot, fault) = Snapshot::try_run(&source, &CompilerOptions::default());

    let trap = fault.expect("expected an out-of-bounds trap").trap;
    assert!(
        matches!(
            trap,
            Trap::ArrayIndexOutOfBounds {
                index,
                total_elements,
                ..
            } if index == position && total_elements == total
        ),
        "got {trap:?}"
    );
    assert_eq!(snapshot.read_as::<i32>("after"), 0);
    assert_eq!(snapshot.read_as::<i32>("next"), 5);
}
