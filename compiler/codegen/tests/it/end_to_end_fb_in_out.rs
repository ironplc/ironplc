//! End-to-end tests for a function block's `VAR_IN_OUT`.
//!
//! The field holds a reference to the variable each invocation binds it to,
//! so the block reads and writes the caller's variable in place: a write is
//! in the variable when the invocation returns, and one invocation can bind
//! another variable than the last. The full semantic analysis runs first,
//! as the end-to-end harness does not run every rule.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use rstest::rstest;

use crate::common::run_scans;

fn options() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3)
}

/// Runs one scan per row of `trace` after writing the row's `i`, and checks
/// the row's variables after the scan, once the full semantic analysis
/// accepts `source`.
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

const ACC: &str = "
FUNCTION_BLOCK ACC
  VAR_IN_OUT
    n : INT;
  END_VAR
  VAR_INPUT
    d : INT;
  END_VAR
  VAR_OUTPUT
    q : INT;
  END_VAR
  n := n + d;
  q := n;
END_FUNCTION_BLOCK
";

// The block writes the variable the invocation binds, which keeps the
// value between scans, and one instance binds two variables in turn.
#[test]
fn end_to_end_when_fb_in_out_bound_then_caller_variable_updated() {
    let source = format!(
        "{ACC}
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR
    a : ACC;
    x : INT;
    y : INT;
    qx : INT;
    qy : INT;
  END_VAR
  a(n := x, d := i);
  qx := a.q;
  a(n := y, d := 10);
  qy := a.q;
END_PROGRAM"
    );
    assert_trace(
        &source,
        &["x", "y", "qx", "qy"],
        &[
            (1, &[1, 10, 1, 10]),
            (2, &[3, 20, 3, 20]),
            (5, &[8, 30, 8, 30]),
        ],
    );
}

// An array element at a variable subscript, a structure field and a field
// of an array element, each bound by reference.
#[test]
fn end_to_end_when_fb_in_out_bound_to_element_or_field_then_updated_in_place() {
    let source = format!(
        "
TYPE
  PT : STRUCT
    x : INT;
    y : INT;
  END_STRUCT;
END_TYPE
{ACC}
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR
    a : ACC;
    arr : ARRAY[1..3] OF INT;
    p : PT;
    pa : ARRAY[1..3] OF PT;
    e1 : INT;
    e2 : INT;
    e3 : INT;
    px : INT;
    py : INT;
    f2 : INT;
  END_VAR
  a(n := arr[i], d := 5);
  a(n := p.x, d := 1);
  a(n := pa[i].y, d := 2);
  e1 := arr[1];
  e2 := arr[2];
  e3 := arr[3];
  px := p.x;
  py := p.y;
  f2 := pa[2].y;
END_PROGRAM"
    );
    assert_trace(
        &source,
        &["e1", "e2", "e3", "px", "py", "f2"],
        &[
            (2, &[0, 5, 0, 1, 0, 2]),
            (2, &[0, 10, 0, 2, 0, 4]),
            (1, &[5, 10, 0, 3, 0, 4]),
        ],
    );
}

// The block passes its VAR_IN_OUT on to a function's and to another
// block's, which write the caller's variable.
#[test]
fn end_to_end_when_fb_in_out_passed_on_then_caller_variable_updated() {
    let source = format!(
        "
FUNCTION BUMP : INT
  VAR_IN_OUT
    v : INT;
  END_VAR
  v := v + 100;
  BUMP := v;
END_FUNCTION
{ACC}
FUNCTION_BLOCK OUTER
  VAR_IN_OUT
    m : INT;
  END_VAR
  VAR
    inner : ACC;
    r : INT;
  END_VAR
  r := BUMP(m);
  inner(n := m, d := 1);
END_FUNCTION_BLOCK
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR
    o : OUTER;
    x : INT;
  END_VAR
  o(m := x);
END_PROGRAM"
    );
    assert_trace(&source, &["x"], &[(0, &[101]), (0, &[202])]);
}

// Two VAR_IN_OUTs bound to one variable share it: a write through one is
// read through the other in the same invocation.
#[test]
fn end_to_end_when_two_fb_in_outs_bound_to_one_variable_then_writes_shared() {
    let source = "
FUNCTION_BLOCK BOTH
  VAR_IN_OUT
    a : INT;
    b : INT;
  END_VAR
  VAR_OUTPUT
    seen : INT;
  END_VAR
  a := a + 1;
  b := b + 10;
  seen := a;
END_FUNCTION_BLOCK
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR
    f : BOTH;
    x : INT;
    s : INT;
  END_VAR
  f(a := x, b := x);
  s := f.seen;
END_PROGRAM";
    assert_trace(source, &["x", "s"], &[(0, &[11, 11]), (0, &[22, 22])]);
}

// A VAR_IN_OUT of each elementary kind is read and written at its own type.
#[test]
fn end_to_end_when_fb_in_out_of_bool_and_dint_then_written_at_its_type() {
    let source = "
FUNCTION_BLOCK FLIP
  VAR_IN_OUT
    flag : BOOL;
    count : DINT;
  END_VAR
  flag := NOT flag;
  count := count + 100000;
END_FUNCTION_BLOCK
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR
    f : FLIP;
    lit : BOOL;
    total : DINT;
  END_VAR
  f(flag := lit, count := total);
END_PROGRAM";
    assert_trace(
        source,
        &["lit", "total"],
        &[(0, &[1, 100000]), (0, &[0, 200000])],
    );
}

// A STRING and an ARRAY are bound by reference too: the block's writes
// accumulate in the caller's variable from scan to scan.
#[test]
fn end_to_end_when_fb_in_out_of_string_then_caller_string_updated() {
    let source = "
FUNCTION_BLOCK APPEND
  VAR_IN_OUT
    s : STRING[10];
  END_VAR
  s := CONCAT(s, 'a');
END_FUNCTION_BLOCK
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR
    f : APPEND;
    t : STRING[10];
    n : INT;
  END_VAR
  f(s := t);
  n := LEN(t);
END_PROGRAM";
    assert_trace(source, &["n"], &[(0, &[1]), (0, &[2])]);
}

// The block sees as many characters as its VAR_IN_OUT holds, and its write
// stays within the caller's longer string: `next` is not touched, and `s` can
// still hold ten characters.
#[test]
fn end_to_end_when_fb_in_out_string_shorter_than_caller_string_then_writes_within_it() {
    let source = "
FUNCTION_BLOCK FILL
  VAR_IN_OUT
    s : STRING[4];
  END_VAR
  VAR_OUTPUT
    seen : INT;
  END_VAR
  seen := LEN(s);
  s := 'ABCDEFGH';
END_FUNCTION_BLOCK
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR
    s : STRING[10];
    next : STRING[10];
    f : FILL;
    seen : INT;
    written : BOOL;
    kept : BOOL;
    refilled : INT;
  END_VAR
  s := '0123456789';
  next := 'next';
  f(s := s, seen => seen);
  written := s = 'ABCD';
  kept := next = 'next';
  s := '0123456789';
  refilled := LEN(s);
END_PROGRAM";
    assert_trace(
        source,
        &["seen", "written", "kept", "refilled"],
        &[(0, &[4, 1, 1, 10]), (0, &[4, 1, 1, 10])],
    );
}

// The block would write past the end of a shorter string or array, so the
// analysis refuses the program.
#[rstest]
#[case::string("STRING[20]", "STRING[4]", "p := 'ABCDEFGHIJKLMNOPQRST';")]
#[case::array("ARRAY[0..9] OF INT", "ARRAY[0..4] OF INT", "p[9] := 1;")]
#[case::integer_for_array("ARRAY[0..9] OF INT", "INT", "p[9] := 1;")]
fn analyze_when_fb_in_out_writes_past_caller_variable_then_p4059(
    #[case] parameter: &str,
    #[case] argument: &str,
    #[case] write: &str,
) {
    let source = format!(
        "
FUNCTION_BLOCK FILL
  VAR_IN_OUT p : {parameter}; END_VAR
  {write}
END_FUNCTION_BLOCK
PROGRAM main
  VAR a : {argument}; b : {argument}; f : FILL; END_VAR
  f(p := a);
END_PROGRAM"
    );
    let options = options();
    let library = parse_program(&source, &FileId::default(), &options).unwrap();
    let (_, context) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
    let codes: Vec<&str> = context
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code.as_str())
        .collect();
    assert_eq!(codes, [Problem::FunctionCallInOutArgTypeMismatch.code()]);
}

#[test]
fn end_to_end_when_fb_in_out_of_array_then_caller_element_updated() {
    let source = "
FUNCTION_BLOCK BUMP_AT
  VAR_IN_OUT
    a : ARRAY[1..3] OF INT;
  END_VAR
  VAR_INPUT
    k : INT;
  END_VAR
  a[k] := a[k] + 1;
END_FUNCTION_BLOCK
PROGRAM main
  VAR_INPUT
    i : INT;
  END_VAR
  VAR
    f : BUMP_AT;
    arr : ARRAY[1..3] OF INT;
    e1 : INT;
    e2 : INT;
  END_VAR
  f(a := arr, k := i);
  e1 := arr[1];
  e2 := arr[2];
END_PROGRAM";
    assert_trace(
        source,
        &["e1", "e2"],
        &[(2, &[0, 1]), (2, &[0, 2]), (1, &[1, 2])],
    );
}

// A member of a structure the VAR_IN_OUT refers to is not reached yet: it
// is refused, not compiled by value.
#[test]
fn compile_when_fb_in_out_structure_member_written_then_not_implemented() {
    let source = "
TYPE PT : STRUCT x : INT; y : INT; END_STRUCT; END_TYPE
FUNCTION_BLOCK SETP
  VAR_IN_OUT p : PT; END_VAR
  p.y := p.y + 3;
END_FUNCTION_BLOCK
PROGRAM main
  VAR f : SETP; v : PT; END_VAR
  f(p := v);
END_PROGRAM";
    let diagnostic = crate::common::try_parse_and_compile(source, &options())
        .expect_err("compile should refuse the program");
    assert_eq!(diagnostic.code, "P9999", "{diagnostic:?}");
}
