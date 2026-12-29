//! End-to-end tests for an array element or a structure field passed to a
//! function's `VAR_IN_OUT` parameter (issue #2615).
//!
//! The parameter refers to the caller's element in place, so the function's
//! write is in the element when the call returns, and a read after a write in
//! the same call sees the write. The program's variables keep their values
//! between scans, and `i` is written before each scan, so each test runs
//! several scans and checks every element after each one.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;

use crate::common::run_scans;

fn options() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3)
}

/// Runs one scan per row of `trace` after writing the row's `i`, and checks
/// the row's variables after the scan. The full semantic analysis must accept
/// `source` first: the end-to-end harness does not run every rule.
fn assert_trace(source: &str, names: &[&str], trace: &[(i32, &[i32])]) {
    let options = options();
    let library = parse_program(source, &FileId::default(), &options).unwrap();
    let (_, context) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "check refused the program: {:?}",
        context.diagnostics()
    );
    run_scans(source, &options, |session| {
        for (cycle, (i, expected)) in trace.iter().enumerate() {
            session.write("i", *i);
            session.scan(cycle as u64 * 100_000).unwrap();
            for (name, value) in names.iter().zip(expected.iter()) {
                assert_eq!(
                    session.read_as::<i32>(name),
                    *value,
                    "`{name}` in cycle {cycle} (i = {i})"
                );
            }
        }
    });
}

const BUMP: &str = "
FUNCTION BUMP : INT
  VAR_IN_OUT
    n : INT;
  END_VAR
  VAR_INPUT
    d : INT;
  END_VAR
  n := n + d;
  BUMP := n;
END_FUNCTION
";

// An element of an array whose lower bound is 1, at a variable subscript and
// at a literal subscript passed by name.
#[test]
fn end_to_end_when_in_out_argument_is_array_element_then_element_updated_in_place() {
    let source = format!(
        "{BUMP}
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR_OUTPUT
    r : INT;
    s : INT;
    e1 : INT;
    e2 : INT;
    e3 : INT;
  END_VAR
  VAR
    arr : ARRAY[1..3] OF INT;
  END_VAR
  r := BUMP(arr[i], 5);
  s := BUMP(n := arr[3], d := 1);
  e1 := arr[1];
  e2 := arr[2];
  e3 := arr[3];
END_PROGRAM"
    );
    assert_trace(
        &source,
        &["r", "s", "e1", "e2", "e3"],
        &[
            (1, &[5, 1, 5, 0, 1]),
            (3, &[6, 7, 5, 0, 7]),
            (2, &[5, 8, 5, 5, 8]),
        ],
    );
}

// A field of a structure, and a field of an element of an array of
// structures at a variable subscript.
#[test]
fn end_to_end_when_in_out_argument_is_struct_field_then_field_updated_in_place() {
    let source = format!(
        "
TYPE
  PT : STRUCT
    x : INT;
    y : INT;
  END_STRUCT;
END_TYPE
{BUMP}
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR_OUTPUT
    r1 : INT;
    r2 : INT;
    px : INT;
    e1 : INT;
    e2 : INT;
    e3 : INT;
  END_VAR
  VAR
    p  : PT;
    pa : ARRAY[1..3] OF PT;
  END_VAR
  r1 := BUMP(p.x, 5);
  r2 := BUMP(pa[i].x, 1);
  px := p.x;
  e1 := pa[1].x;
  e2 := pa[2].x;
  e3 := pa[3].x;
END_PROGRAM"
    );
    assert_trace(
        &source,
        &["r1", "r2", "px", "e1", "e2", "e3"],
        &[
            (1, &[5, 1, 5, 1, 0, 0]),
            (3, &[10, 1, 10, 1, 0, 1]),
            (1, &[15, 2, 15, 2, 0, 1]),
        ],
    );
}

// The field next to the one passed keeps its value: the reference names
// one slot of the structure.
#[test]
fn end_to_end_when_in_out_argument_is_struct_field_then_other_fields_unchanged() {
    let source = format!(
        "
TYPE
  PT : STRUCT
    x : INT;
    y : INT;
  END_STRUCT;
END_TYPE
{BUMP}
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR_OUTPUT
    r : INT;
    x2 : INT;
    y1 : INT;
    y2 : INT;
    y3 : INT;
  END_VAR
  VAR
    pa : ARRAY[1..3] OF PT;
  END_VAR
  r := BUMP(pa[i].y, 7);
  x2 := pa[2].x;
  y1 := pa[1].y;
  y2 := pa[2].y;
  y3 := pa[3].y;
END_PROGRAM"
    );
    assert_trace(
        &source,
        &["x2", "y1", "y2", "y3"],
        &[(2, &[0, 0, 7, 0]), (2, &[0, 0, 14, 0]), (3, &[0, 0, 14, 7])],
    );
}

// The function reads the parameter after writing it in the same call, and
// sees its own write, as a reference to the caller's element gives.
#[test]
fn end_to_end_when_in_out_element_written_then_read_in_same_call_then_reads_write() {
    let source = "
FUNCTION TWICE : INT
  VAR_IN_OUT
    n : INT;
  END_VAR
  n := n + 1;
  n := n * 2;
  TWICE := n;
END_FUNCTION
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR_OUTPUT
    r : INT;
    e0 : INT;
    e1 : INT;
  END_VAR
  VAR
    arr : ARRAY[0..1] OF INT;
  END_VAR
  r := TWICE(arr[i]);
  e0 := arr[0];
  e1 := arr[1];
END_PROGRAM";
    assert_trace(
        source,
        &["r", "e0", "e1"],
        &[(1, &[2, 0, 2]), (1, &[6, 0, 6]), (0, &[2, 2, 6])],
    );
}

// A subscript outside the array's bounds traps, as any other subscript does,
// rather than passing a reference to storage past the array.
#[test]
fn end_to_end_when_in_out_element_subscript_out_of_bounds_then_traps() {
    let source = format!(
        "{BUMP}
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR
    r : INT;
    arr : ARRAY[1..3] OF INT;
    after : INT;
  END_VAR
  r := BUMP(arr[i], 5);
END_PROGRAM"
    );
    run_scans(&source, &options(), |session| {
        session.write("i", 4);
        assert!(session.scan(0).is_err(), "subscript 4 of ARRAY[1..3]");
        assert_eq!(session.read_as::<i32>("after"), 0);
    });
}
