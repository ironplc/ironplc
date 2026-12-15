//! End-to-end tests for an array of arrays (`rows : ARRAY[1..2] OF Row`, where
//! `Row` is an array type): an element of an inner array read and written
//! (REQ-LOW-codegen-215), and a whole inner array copied into or out of one
//! (`rows[1] := row`, `row := rows[1]`, `rows[1] := rows[2]`)
//! (REQ-LOW-codegen-216).
//!
//! An array of arrays is laid out as the multi-dimensional array it
//! flattens to (ADR-0023), so an inner array is a run of the outer array's
//! slots, or of its strings for an inner array of STRING. Each copy test reads back through the source, the destination and
//! a neighbouring inner array: reading only the destination cannot tell a
//! copy from an alias, a copy to the wrong inner array, or an over-copy.

use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm::error::Trap;
use rstest::rstest;

use crate::common::{assert_run, assert_run_with, parse_and_try_run, Snapshot};

/// The inner array type of most tests.
const ROW: &str = "
TYPE
  Row : ARRAY[1..3] OF DINT;
END_TYPE
";

// The reproducer of issue 1953: an element of an inner array, at literal
// subscripts and at subscripts computed at run time, is its own storage.
#[test]
fn end_to_end_when_inner_array_element_written_then_reads_back() {
    assert_run::<i32>(
        &format!(
            "{ROW}
PROGRAM main
  VAR rows : ARRAY[1..2] OF Row; i : DINT := 2; j : DINT := 3;
      x : DINT; y : DINT; z : DINT; END_VAR
  rows[1][2] := 12;
  rows[2][3] := 23;
  rows[i][1] := 21;
  x := rows[1][2] + rows[2][1];
  y := rows[i][j];
  z := rows[1][3];
END_PROGRAM
"
        ),
        &[("x", 33), ("y", 23), ("z", 0)],
    );
}

// A whole inner array copied in from a variable, copied to another inner
// array and copied out: each copy has storage of its own, so later writes to
// the source change neither the copy nor the other inner arrays.
#[test]
fn end_to_end_when_inner_array_copied_in_out_and_between_then_values_move() {
    assert_run::<i32>(
        &format!(
            "{ROW}
PROGRAM main
  VAR rows : ARRAY[1..2] OF Row; row : Row; back : Row; i : DINT := 2;
      a : DINT; b : DINT; c : DINT; d : DINT; e : DINT; f : DINT; END_VAR
  row[1] := 1; row[2] := 9; row[3] := 3;
  rows[1] := row;
  row[1] := 100;
  rows[i] := rows[1];
  rows[2][2] := 22;
  back := rows[2];
  rows[2][3] := 33;
  a := rows[1][2]; b := rows[2][2]; c := back[2]; d := back[3]; e := rows[i][1];
  f := rows[1][1];
END_PROGRAM
"
        ),
        &[("a", 9), ("b", 22), ("c", 22), ("d", 3), ("e", 1), ("f", 1)],
    );
}

// An array of arrays as a field of a structure: an inner array copied into
// and out of the field, and the structure copied whole.
#[test]
fn end_to_end_when_inner_array_of_structure_field_copied_then_values_move() {
    assert_run::<i32>(
        "
TYPE
  Row : ARRAY[1..3] OF DINT;
  Holder : STRUCT k : DINT; rows : ARRAY[1..2] OF Row; END_STRUCT;
END_TYPE
PROGRAM main
  VAR s : Holder; row : Row; t : Holder; a : DINT; b : DINT; c : DINT; k : DINT; END_VAR
  s.k := 4;
  s.rows[2][3] := 7;
  row[2] := 5;
  s.rows[1] := row;
  row := s.rows[2];
  t := s;
  a := s.rows[1][2]; b := row[3]; c := t.rows[2][3]; k := s.k;
END_PROGRAM
",
        &[("a", 5), ("b", 7), ("c", 7), ("k", 4)],
    );
}

// An array of arrays of structures: a field of an element, an element copied
// out, and an inner array copied out and back in.
#[test]
fn end_to_end_when_array_of_arrays_of_structures_then_fields_and_rows_move() {
    assert_run::<i32>(
        "
TYPE
  Item : STRUCT n : DINT; m : DINT; END_STRUCT;
  ItemRow : ARRAY[1..3] OF Item;
END_TYPE
PROGRAM main
  VAR g : ARRAY[1..2] OF ItemRow; q : Item; nr : ItemRow;
      a : DINT; b : DINT; c : DINT; d : DINT; END_VAR
  g[2][3].n := 2;
  g[1][1].m := 6;
  q := g[2][3];
  nr := g[2];
  g[1] := nr;
  a := q.n; b := g[1][3].n; c := g[1][1].m; d := g[2][3].n;
END_PROGRAM
",
        &[("a", 2), ("b", 2), ("c", 0), ("d", 2)],
    );
}

// A two-dimensional array of arrays, and an array of arrays of arrays: the
// subscripts of every `Index` select the element together, and the outer
// subscripts a whole inner array.
#[test]
fn end_to_end_when_outer_array_has_dimensions_or_three_levels_then_values_move() {
    assert_run::<i32>(
        "
TYPE
  Row : ARRAY[1..3] OF DINT;
  Plane : ARRAY[0..1] OF Row;
END_TYPE
PROGRAM main
  VAR grid : ARRAY[1..2, 1..2] OF Row; row : Row; cube : ARRAY[1..2] OF Plane; pl : Plane;
      a : DINT; b : DINT; c : DINT; d : DINT; e : DINT; END_VAR
  grid[2, 1][3] := 8;
  row[1] := 4;
  grid[1, 2] := row;
  cube[2][1][3] := 6;
  pl := cube[2];
  cube[1][0] := row;
  a := grid[2, 1][3]; b := grid[1, 2][1]; c := pl[1][3]; d := cube[1][0][1];
  e := cube[1][1][1];
END_PROGRAM
",
        &[("a", 8), ("b", 4), ("c", 6), ("d", 4), ("e", 0)],
    );
}

// An array of arrays local to a function, and one in the temporaries of a
// function block, which start again at zero on each call.
#[test]
fn end_to_end_when_array_of_arrays_in_function_and_temporaries_then_values_move() {
    assert_run::<i32>(
        &format!(
            "{ROW}
FUNCTION F : DINT
  VAR_INPUT i : DINT; END_VAR
  VAR rows : ARRAY[1..2] OF Row; row : Row; END_VAR
  row[2] := i;
  rows[2] := row;
  F := rows[2][2] + rows[1][2];
END_FUNCTION
FUNCTION_BLOCK B
  VAR_INPUT i : DINT; END_VAR
  VAR_OUTPUT o : DINT; END_VAR
  VAR_TEMP rows : ARRAY[1..2] OF Row; END_VAR
  rows[1][1] := rows[1][1] + i;
  o := rows[1][1];
END_FUNCTION_BLOCK
PROGRAM main
  VAR a : DINT; b : B; c : DINT; END_VAR
  a := F(i := 5);
  b(i := 3);
  b(i := 4);
  c := b.o;
END_PROGRAM
"
        ),
        &[("a", 5), ("c", 4)],
    );
}

// The inner array type's initial value initializes each inner array, and a
// flat initializer for the outer array fills its elements in order.
#[test]
fn end_to_end_when_array_of_arrays_initialized_then_elements_hold_initial_values() {
    assert_run::<i32>(
        "
TYPE
  Row : ARRAY[1..3] OF DINT := [1, 2, 3];
  Plain : ARRAY[1..3] OF DINT;
END_TYPE
PROGRAM main
  VAR rows : ARRAY[1..2] OF Row; flat : ARRAY[1..2] OF Plain := [1, 2, 3, 4, 5, 6];
      a : DINT; b : DINT; c : DINT; END_VAR
  a := rows[2][3]; b := rows[1][1]; c := flat[2][3];
END_PROGRAM
",
        &[("a", 3), ("b", 1), ("c", 6)],
    );
}

// An array of arrays reached through a reference to it.
#[test]
fn end_to_end_when_array_of_arrays_through_reference_then_values_move() {
    assert_run_with::<i32>(
        "
TYPE
  Row : ARRAY[1..3] OF DINT;
  Rows : ARRAY[1..2] OF Row;
END_TYPE
PROGRAM main
  VAR rows : Rows; p : REF_TO Rows; a : DINT; b : DINT; END_VAR
  rows[2][2] := 9;
  p := REF(rows);
  a := p^[2][2];
  p^[1][3] := 4;
  b := rows[1][3];
END_PROGRAM
",
        &CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        &[("a", 9), ("b", 4)],
    );
}

// An array of arrays as a field of an element of an array of structures,
// read and written an element at a time and copied with its structure.
#[test]
fn end_to_end_when_array_of_arrays_field_of_array_of_structures_then_values_move() {
    assert_run::<i32>(
        "
TYPE
  Row : ARRAY[1..3] OF DINT;
  Rec : STRUCT m : ARRAY[1..2] OF Row; END_STRUCT;
END_TYPE
PROGRAM main
  VAR recs : ARRAY[1..2] OF Rec; r : Rec; m : ARRAY[1..2] OF Row;
      a : DINT; b : DINT; c : DINT; d : DINT; END_VAR
  recs[2].m[1][3] := 5;
  recs[2].m[2][3] := 7;
  r := recs[2];
  m := recs[2].m;
  recs[1] := r;
  a := recs[2].m[1][3]; b := r.m[2][3]; c := m[2][3]; d := recs[1].m[2][3];
END_PROGRAM
",
        &[("a", 5), ("b", 7), ("c", 7), ("d", 7)],
    );
}

// An element of an inner array as the base of a bit access and as the
// target of a loop.
#[test]
fn end_to_end_when_inner_array_element_bit_and_loop_then_values_move() {
    assert_run::<i32>(
        "
TYPE
  Row : ARRAY[1..3] OF WORD;
END_TYPE
PROGRAM main
  VAR rows : ARRAY[1..2] OF Row; i : DINT; s : DINT; END_VAR
  rows[1][2].3 := TRUE;
  FOR i := 1 TO 3 DO rows[2][i] := INT_TO_WORD(DINT_TO_INT(i)); END_FOR;
  s := WORD_TO_DINT(rows[2][3]) + WORD_TO_DINT(rows[1][2]);
END_PROGRAM
",
        &[("s", 11)],
    );
}

// A global array of arrays, an inner array of which a program copies out.
#[test]
fn end_to_end_when_global_array_of_arrays_inner_array_copied_then_values_move() {
    assert_run::<i32>(
        &format!(
            "{ROW}
CONFIGURATION config
  VAR_GLOBAL
    grows : ARRAY[1..2] OF Row;
  END_VAR
  RESOURCE res ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM plc_task_instance WITH plc_task : main;
  END_RESOURCE
END_CONFIGURATION

PROGRAM main
  VAR_EXTERNAL grows : ARRAY[1..2] OF Row; END_VAR
  VAR a : DINT; row : Row; END_VAR
  grows[2][1] := 11;
  row := grows[2];
  a := row[1];
END_PROGRAM
"
        ),
        &[("a", 11)],
    );
}

// An element of an inner array of STRING, read and written.
#[test]
fn end_to_end_when_inner_array_of_strings_element_written_then_reads_back() {
    assert_run::<i32>(
        "
TYPE
  Names : ARRAY[1..3] OF STRING[4];
END_TYPE
PROGRAM main
  VAR names : ARRAY[1..2] OF Names; s : STRING[4]; t : STRING[4]; ok : DINT; END_VAR
  names[1][2] := 'ab';
  names[2][3] := 'cd';
  s := names[1][2];
  t := names[2][3];
  IF s = 'ab' AND t = 'cd' AND LEN(names[2][2]) = 0 THEN ok := 1; END_IF;
END_PROGRAM
",
        &[("ok", 1)],
    );
}

// The position is checked against the whole array, as for the
// multi-dimensional array an array of arrays flattens to (ADR-0023): an
// inner subscript past its inner array's end reads the next inner array.
#[test]
fn end_to_end_when_inner_subscript_past_inner_end_then_reads_next_inner_array() {
    assert_run::<i32>(
        &format!(
            "{ROW}
PROGRAM main
  VAR rows : ARRAY[1..2] OF Row; j : DINT := 4; a : DINT; END_VAR
  rows[2][1] := 7;
  a := rows[1][j];
END_PROGRAM
"
        ),
        &[("a", 7)],
    );
}

// A position past the end of the whole array traps.
#[test]
fn end_to_end_when_inner_array_element_past_end_then_traps() {
    let source = format!(
        "{ROW}
PROGRAM main
  VAR rows : ARRAY[1..2] OF Row; i : DINT := 3; a : DINT; END_VAR
  a := rows[i][1];
END_PROGRAM
"
    );
    let result = parse_and_try_run(&source, &CompilerOptions::default());

    let trap = result.expect_err("expected an out-of-bounds trap").trap;
    assert!(
        matches!(
            trap,
            Trap::ArrayIndexOutOfBounds {
                index: 6,
                total_elements: 6,
                ..
            }
        ),
        "got {trap:?}"
    );
}

// A copy into an inner array past the end of the outer array traps before
// it writes.
#[test]
fn end_to_end_when_inner_array_copied_past_end_then_traps() {
    let source = format!(
        "{ROW}
PROGRAM main
  VAR rows : ARRAY[1..2] OF Row; row : Row; i : DINT := 3; END_VAR
  rows[i] := row;
END_PROGRAM
"
    );
    let result = parse_and_try_run(&source, &CompilerOptions::default());

    let trap = result.expect_err("expected an out-of-bounds trap").trap;
    assert!(
        matches!(trap, Trap::ArrayIndexOutOfBounds { .. }),
        "got {trap:?}"
    );
}

#[test]
fn debug_var_names_when_array_of_arrays_then_type_name_is_array_of_array() {
    let container = crate::common::parse_and_compile(
        &format!(
            "{ROW}
PROGRAM main
  VAR rows : ARRAY[1..2] OF Row; END_VAR
END_PROGRAM
"
        ),
        &CompilerOptions::default(),
    );
    let debug = container.debug_section.as_ref().unwrap();
    let entry = debug.var_names.iter().find(|v| v.name == "rows").unwrap();
    assert_eq!(entry.type_name, "ARRAY OF ARRAY OF DINT");
}

/// The inner array type of the STRING tests.
const NAMES: &str = "
TYPE
  Names : ARRAY[1..3] OF STRING[4];
END_TYPE
";

// The first case of issue 2752: a whole inner array of STRING copied in from
// a variable, copied to another inner array and copied out. Each string
// keeps its own length and its declared maximum, so a longer string stored
// into the copy is cut to four characters, and the inner arrays on either
// side are left as they were.
#[test]
fn end_to_end_when_inner_array_of_strings_copied_in_out_and_between_then_strings_move() {
    assert_run::<i32>(
        &format!(
            "{NAMES}
PROGRAM main
  VAR names : ARRAY[1..3] OF Names; one : Names; back : Names; i : DINT := 2;
      copied : BOOL; between : BOOL; out : BOOL; source_kept : BOOL;
      neighbour_kept : BOOL; cut : BOOL; END_VAR
  one[1] := 'a'; one[2] := 'bc'; one[3] := 'defg';
  names[i] := one;
  one[1] := 'zz';
  names[3] := names[i];
  names[3][2] := 'xy';
  back := names[3];
  back[1] := 'klmnop';
  copied := names[2][1] = 'a' AND names[2][2] = 'bc' AND names[2][3] = 'defg';
  between := names[3][1] = 'a' AND names[3][2] = 'xy' AND names[3][3] = 'defg';
  out := back[2] = 'xy' AND back[3] = 'defg';
  source_kept := one[1] = 'zz' AND names[3][1] = 'a';
  neighbour_kept := LEN(names[1][1]) = 0 AND LEN(names[1][3]) = 0;
  cut := back[1] = 'klmn';
END_PROGRAM
"
        ),
        &[
            ("copied", 1),
            ("between", 1),
            ("out", 1),
            ("source_kept", 1),
            ("neighbour_kept", 1),
            ("cut", 1),
        ],
    );
}

// An array of arrays of STRING as a field of a structure: the inner array is
// the run of the field's strings, which lie one after another, so a copy
// into the second one lands on its strings and leaves the first inner array
// and the next field as they were.
#[test]
fn end_to_end_when_inner_array_of_strings_of_structure_field_copied_then_strings_move() {
    assert_run::<i32>(
        &format!(
            "{NAMES}
TYPE
  Holder : STRUCT names : ARRAY[1..2] OF Names; n : DINT; END_STRUCT;
END_TYPE
PROGRAM main
  VAR h : Holder; one : Names; back : Names; i : DINT := 2;
      copied : BOOL; out : BOOL; neighbour_kept : BOOL; END_VAR
  one[1] := 'a'; one[2] := 'bc'; one[3] := 'defg';
  h.n := 7;
  h.names[1][3] := 'q';
  h.names[i] := one;
  back := h.names[i];
  copied := h.names[2][1] = 'a' AND h.names[2][2] = 'bc' AND h.names[2][3] = 'defg';
  out := back[1] = 'a' AND back[3] = 'defg';
  neighbour_kept := h.names[1][3] = 'q' AND LEN(h.names[1][1]) = 0 AND h.n = 7;
END_PROGRAM
"
        ),
        &[("copied", 1), ("out", 1), ("neighbour_kept", 1)],
    );
}

// Inner arrays of one STRING[1], seven bytes each, shorter than a slot. The
// array is declared last, and the program compares no strings, which would
// lay out scratch strings after it, so the data region ends with the array:
// a check that loaded the slot at the position of the last inner array
// would read past the end of the region.
#[test]
fn end_to_end_when_inner_arrays_shorter_than_slot_copied_then_strings_move() {
    let snapshot = Snapshot::run(
        "
TYPE
  One : ARRAY[1..1] OF STRING[1];
END_TYPE
PROGRAM main
  VAR c : One; d : One; last : STRING[1]; first : STRING[1]; middle : STRING[1] := 'm';
      i : DINT := 3; cs : ARRAY[1..3] OF One; END_VAR
  c[1] := 'x';
  cs[i] := c;
  cs[1] := cs[i];
  d := cs[3];
  last := d[1];
  d := cs[1];
  first := d[1];
  d := cs[2];
  middle := d[1];
END_PROGRAM
",
        &CompilerOptions::default(),
    );

    assert_eq!(snapshot.read("last"), "x");
    assert_eq!(snapshot.read("first"), "x");
    assert_eq!(snapshot.read("middle"), "");
}

// An inner array of WSTRING is the run of its wide strings, each two bytes a
// character, and the copy keeps their width.
#[test]
fn end_to_end_when_inner_array_of_wstrings_copied_then_wide_strings_move() {
    assert_run::<i32>(
        r#"
TYPE
  Wide : ARRAY[1..2] OF WSTRING[3];
END_TYPE
PROGRAM main
  VAR ws : ARRAY[1..2] OF Wide; w : Wide; back : Wide; i : DINT := 2;
      copied : BOOL; out : BOOL; END_VAR
  w[1] := "ab"; w[2] := "cde";
  ws[i] := w;
  back := ws[2];
  copied := ws[2][1] = "ab" AND ws[2][2] = "cde" AND LEN(ws[1][2]) = 0;
  out := back[1] = "ab" AND back[2] = "cde";
END_PROGRAM
"#,
        &[("copied", 1), ("out", 1)],
    );
}

// A copy into or out of an inner array of STRING past either end of the
// outer array traps before it moves anything: a position below the first
// string as well as one past the last. `after` is never set, and the
// variable laid out right after the array keeps its value.
#[rstest]
#[case::past_end_destination("names[i] := one;", 4, 9)]
#[case::past_end_source("one := names[i];", 4, 9)]
#[case::before_start_destination("names[i] := one;", 0, -3)]
fn end_to_end_when_inner_array_of_strings_copied_out_of_bounds_then_traps(
    #[case] statement: &str,
    #[case] i: i32,
    #[case] position: i32,
) {
    let source = format!(
        "{NAMES}
PROGRAM main
  VAR names : ARRAY[1..3] OF Names; next : STRING[8] := 'keep'; one : Names;
      i : DINT := {i}; after : BOOL; END_VAR
  one[1] := 'abcd';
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
                total_elements: 9,
                ..
            } if index == position
        ),
        "got {trap:?}"
    );
    assert_eq!(snapshot.read_as::<i32>("after"), 0);
    assert_eq!(snapshot.read("next"), "keep");
}
