//! End-to-end tests for the structures and arrays a function, method or
//! function block declares for itself, which have a data region of their own
//! (REQ-LOW-codegen-206, ADR-0068): a function's or method's `VAR_INPUT`,
//! `VAR` and `VAR_TEMP`, and a block's `VAR_TEMP`.
//!
//! The run is static, as the body's slots are, and the prologue sets it up
//! on every call, so each test calls the body twice and reads back what the
//! second call left: a value that survived the first call would show there.
//! The scan tests do the same across scans, beside a variable that keeps
//! its value, which shows that a value that survived a scan would be seen.

use ironplc_parser::options::CompilerOptions;

use crate::common::{assert_run, assert_run_with, run_scans};

/// The structure the tests declare.
const TYPES: &str = "
TYPE
  P : STRUCT a : DINT; b : DINT; END_STRUCT;
  TAG : STRUCT code : STRING[6]; n : DINT; END_STRUCT;
  A3 : ARRAY[1..3] OF DINT;
END_TYPE
";

// A function's own structure is read and written in its own storage, and
// starts again from its starting value on every call.
#[test]
fn end_to_end_when_function_local_structure_written_then_starts_again_each_call() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION F : DINT
  VAR_INPUT d : DINT; END_VAR
  VAR l : P := (a := 7); t : P; END_VAR
  VAR_TEMP u : P; END_VAR
  l.a := l.a + d;
  t.b := t.b + d;
  u.b := u.b + 1;
  F := l.a * 100 + t.b * 10 + u.b;
END_FUNCTION

PROGRAM main
  VAR r1 : DINT; r2 : DINT; END_VAR
  r1 := F(d := 1);
  r2 := F(d := 2);
END_PROGRAM
"
        ),
        &[("r1", 811), ("r2", 921)],
    );
}

// A structure input is a copy of the caller's argument: the function reads
// its fields, and a store into it leaves the caller's variable as it was.
#[test]
fn end_to_end_when_function_writes_structure_input_then_caller_unchanged() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION F : DINT
  VAR_INPUT i : P; END_VAR
  i.a := i.a + 100;
  F := i.a + i.b;
END_FUNCTION

PROGRAM main
  VAR q : P := (a := 1, b := 2); r1 : DINT; r2 : DINT; qa : DINT; END_VAR
  r1 := F(i := q);
  r2 := F(i := q);
  qa := q.a;
END_PROGRAM
"
        ),
        &[("r1", 103), ("r2", 103), ("qa", 1)],
    );
}

// A function's own arrays: of elements, of structures, with a copy of a
// structure into an element, and an array input.
#[test]
fn end_to_end_when_function_local_arrays_written_then_read_back() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION SUM3 : DINT
  VAR_INPUT v : A3; END_VAR
  v[1] := 0;
  SUM3 := v[1] + v[2] + v[3];
END_FUNCTION

FUNCTION F : DINT
  VAR_INPUT d : DINT; END_VAR
  VAR arr : ARRAY[1..3] OF DINT; ps : ARRAY[1..2] OF P; l : P; END_VAR
  arr[1] := 5;
  arr[2] := arr[2] + d;
  arr[3] := 30;
  l.b := 4;
  ps[d] := l;
  F := SUM3(v := arr) * 100 + arr[1] * 10 + ps[d].b;
END_FUNCTION

PROGRAM main
  VAR r1 : DINT; r2 : DINT; END_VAR
  r1 := F(d := 1);
  r2 := F(d := 2);
END_PROGRAM
"
        ),
        &[("r1", 3154), ("r2", 3254)],
    );
}

// A function's own structure passed as another function's input, and copied
// into the function's structure result.
#[test]
fn end_to_end_when_function_local_passed_and_returned_then_values_move() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION G : DINT
  VAR_INPUT i : P; END_VAR
  G := i.a * 10 + i.b;
END_FUNCTION

FUNCTION MK : P
  VAR_INPUT x : DINT; END_VAR
  VAR l : P; END_VAR
  l.a := x;
  l.b := G(i := l);
  MK := l;
END_FUNCTION

PROGRAM main
  VAR p : P; a : DINT; b : DINT; END_VAR
  p := MK(x := 4);
  a := p.a;
  b := p.b;
END_PROGRAM
"
        ),
        &[("a", 4), ("b", 40)],
    );
}

// A STRING field of a function's own structure has its header set up on
// every call.
#[test]
fn end_to_end_when_function_local_structure_holds_string_then_string_starts_empty() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION F : DINT
  VAR_INPUT s : STRING[6]; END_VAR
  VAR t : TAG; END_VAR
  F := LEN(t.code);
  t.code := s;
  F := F * 10 + LEN(t.code);
END_FUNCTION

PROGRAM main
  VAR r1 : DINT; r2 : DINT; END_VAR
  r1 := F(s := 'abc');
  r2 := F(s := 'abcd');
END_PROGRAM
"
        ),
        &[("r1", 3), ("r2", 4)],
    );
}

// A block's own `VAR_TEMP` structure starts again on every call.
#[test]
fn end_to_end_when_block_temp_structure_written_then_starts_again_each_call() {
    assert_run::<i32>(
        &format!(
            "{TYPES}
FUNCTION_BLOCK FB
  VAR_OUTPUT o : DINT; END_VAR
  VAR_TEMP t : P; ts : ARRAY[1..2] OF P; END_VAR
  t.b := t.b + 5;
  ts[2] := t;
  o := ts[2].b;
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB; o1 : DINT; o2 : DINT; END_VAR
  f();
  o1 := f.o;
  f();
  o2 := f.o;
END_PROGRAM
"
        ),
        &[("o1", 5), ("o2", 5)],
    );
}

// A method's own structure, and its structure input, have storage of their
// own, as a function's do.
#[test]
fn end_to_end_when_method_local_and_input_structures_used_then_values_move() {
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };
    assert_run_with::<i32>(
        &format!(
            "{TYPES}
FUNCTION_BLOCK FB
  VAR n : DINT; END_VAR
  METHOD M : DINT
    VAR_INPUT i : P; END_VAR
    VAR l : P; END_VAR
    l.a := l.a + i.a;
    i.b := 0;
    n := n + 1;
    M := l.a * 10 + n;
  END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB; q : P := (a := 3, b := 9); r1 : DINT; r2 : DINT; qb : DINT; END_VAR
  r1 := f.M(i := q);
  r2 := f.M(i := q);
  qb := q.b;
END_PROGRAM
"
        ),
        &options,
        &[("r1", 31), ("r2", 32), ("qb", 9)],
    );
}

/// Runs `source` with `options` for two scans, and asserts that each of
/// `names` reads `first` after the first scan and `second` after the second.
fn assert_two_scans(source: &str, options: &CompilerOptions, expected: &[(&str, i32, i32)]) {
    run_scans(source, options, |session| {
        session.scan(0).unwrap();
        let first: Vec<i32> = expected
            .iter()
            .map(|(name, _, _)| session.read_as::<i32>(name))
            .collect();
        session.scan(0).unwrap();
        let second: Vec<i32> = expected
            .iter()
            .map(|(name, _, _)| session.read_as::<i32>(name))
            .collect();
        let want_first: Vec<i32> = expected.iter().map(|(_, first, _)| *first).collect();
        let want_second: Vec<i32> = expected.iter().map(|(_, _, second)| *second).collect();
        assert_eq!(first, want_first, "after the first scan: {expected:?}");
        assert_eq!(second, want_second, "after the second scan: {expected:?}");
    });
}

// Across scans, a program's `VAR_TEMP` structure, with its STRING field, and
// array, a function's own structure and array, and a block's `VAR_TEMP`
// structure each start again, while the program's `VAR` structure and the
// block's `VAR` keep counting.
#[test]
fn end_to_end_when_scanned_twice_then_temporaries_start_again_and_variables_keep_counting() {
    assert_two_scans(
        &format!(
            "{TYPES}
FUNCTION F : DINT
  VAR l : P := (a := 5); arr : ARRAY[1..2] OF DINT; END_VAR
  l.a := l.a + 1;
  arr[2] := arr[2] + 1;
  F := l.a * 10 + arr[2];
END_FUNCTION

FUNCTION_BLOCK FB
  VAR_OUTPUT o : DINT; kept : DINT; END_VAR
  VAR n : DINT; END_VAR
  VAR_TEMP t : P; END_VAR
  t.b := t.b + 1;
  n := n + 1;
  o := t.b;
  kept := n;
END_FUNCTION_BLOCK

PROGRAM main
  VAR_TEMP t : TAG; ta : ARRAY[1..2] OF DINT; END_VAR
  VAR v : P; f : FB; tn : DINT; tl : DINT; tar : DINT; va : DINT; fr : DINT;
      fo : DINT; fk : DINT; END_VAR
  t.n := t.n + 1;
  t.code := CONCAT(t.code, 'x');
  ta[1] := ta[1] + 1;
  v.a := v.a + 1;
  tn := t.n;
  tl := LEN(t.code);
  tar := ta[1];
  va := v.a;
  fr := F();
  f();
  fo := f.o;
  fk := f.kept;
END_PROGRAM
"
        ),
        &CompilerOptions::default(),
        &[
            ("tn", 1, 1),
            ("tl", 1, 1),
            ("tar", 1, 1),
            ("fr", 61, 61),
            ("fo", 1, 1),
            ("va", 1, 2),
            ("fk", 1, 2),
        ],
    );
}

// Across scans, a method's own structure starts again, while the block's
// field it counts in keeps counting.
#[test]
fn end_to_end_when_method_scanned_twice_then_local_starts_again() {
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };
    assert_two_scans(
        &format!(
            "{TYPES}
FUNCTION_BLOCK FB
  VAR n : DINT; END_VAR
  METHOD M : DINT
    VAR l : P; END_VAR
    l.a := l.a + 1;
    n := n + 1;
    M := l.a * 10 + n;
  END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : FB; r : DINT; END_VAR
  r := f.M();
END_PROGRAM
"
        ),
        &options,
        &[("r", 11, 12)],
    );
}
