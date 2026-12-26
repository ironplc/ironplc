//! End-to-end tests for a reference bound to a variable of another type
//! that is held the same way (`--allow-ref-type-punning`): an access through
//! the reference reads the value the variable holds, and writes inside it.

use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::Snapshot;

/// The CODESYS dialect, which allows type punning.
fn codesys() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::Codesys)
}

#[test]
fn end_to_end_when_real_read_as_dint_then_widens_by_its_sign() {
    let source = "
PROGRAM main
VAR
    x : REAL := -1.0;
    p : POINTER TO DINT;
    d : DINT;
    l : LINT;
END_VAR
    p := ADR(x);
    d := p^;
    l := DINT_TO_LINT(d);
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &codesys());

    assert_eq!(snapshot.read_as::<i32>("d"), -1_082_130_432);
    assert_eq!(snapshot.read_as::<i64>("l"), -1_082_130_432);
}

#[test]
fn end_to_end_when_real_stored_through_pointer_then_dint_reads_same_bits() {
    let source = "
PROGRAM main
VAR
    x : DWORD;
    pr : POINTER TO REAL;
    pd : POINTER TO DINT;
    l : LINT;
END_VAR
    pr := ADR(x);
    pr^ := -1.0;
    pd := ADR(x);
    l := DINT_TO_LINT(pd^);
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &codesys());

    assert_eq!(snapshot.read_as::<i64>("l"), -1_082_130_432);
}

#[test]
fn end_to_end_when_string_stored_through_pointer_to_longer_string_then_stops_at_capacity() {
    let source = "
PROGRAM main
VAR
    s : STRING[3] := 'abc';
    t : STRING[8] := 'xyz';
    p : POINTER TO STRING;
END_VAR
    p := ADR(s);
    p^ := 'QRSTUV';
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &codesys());

    assert_eq!(snapshot.read("s"), "QRS");
    assert_eq!(snapshot.read("t"), "xyz");
}

#[test]
fn end_to_end_when_array_viewed_with_other_bounds_then_elements_in_order() {
    let source = "
PROGRAM main
VAR
    a : ARRAY[1..3] OF DINT := [10, 20, 30];
    p : POINTER TO ARRAY[0..1] OF DINT;
    first : DINT;
    second : DINT;
    stored : DINT;
END_VAR
    p := ADR(a);
    first := p^[0];
    second := p^[1];
    p^[1] := 99;
    stored := a[2];
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &codesys());

    assert_eq!(snapshot.read_as::<i32>("first"), 10);
    assert_eq!(snapshot.read_as::<i32>("second"), 20);
    assert_eq!(snapshot.read_as::<i32>("stored"), 99);
}
