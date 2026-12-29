//! End-to-end tests for the extensible comparisons: GT, GE, EQ, LE and LT
//! called with more than two inputs, each input compared with the next and
//! the comparisons joined by AND.
//!
//! The bytecode equivalence with the joined comparisons is pinned by the
//! REQ-KF-codegen-003 conformance test; these tests run the calls. See
//! `specs/design/keyword-function-forms.md`.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::common::assert_run_with;

// The program of the conformance test that reported the missing form.
e2e_i32!(
    end_to_end_when_conformance_program_then_each_input_compared_with_next,
    "
PROGRAM main
  VAR_OUTPUT
    q1 : BOOL;
    q2 : BOOL;
    q3 : BOOL;
    q4 : BOOL;
    q5 : BOOL;
    q6 : BOOL;
    q7 : BOOL;
    q8 : BOOL;
  END_VAR
  VAR
    a : INT := 3;
    b : INT := 2;
    c : INT := 1;
    d : INT := 4;
    e : INT := 5;
    f : INT := 6;
  END_VAR
  q1 := GT(a, b, c);
  q2 := GT(a, c, b);
  q3 := GE(a, a, c);
  q4 := EQ(e, e, e);
  q5 := EQ(e, e, f);
  q6 := LT(c, b, a);
  q7 := LE(c, a, b);
  q8 := GT(d, c, a);
END_PROGRAM
",
    &[
        ("q1", 1),
        ("q2", 0),
        ("q3", 1),
        ("q4", 1),
        ("q5", 0),
        ("q6", 1),
        ("q7", 0),
        ("q8", 0)
    ],
);

/// The declarations every program here can use: `next`, which counts its
/// calls in `n` and returns the count, and `trace`, which appends the digit
/// `id` to `log` and returns `id`.
const DECLARATIONS: &str = "
FUNCTION next : DINT
  VAR_IN_OUT n : DINT; END_VAR
  n := n + 1;
  next := n;
END_FUNCTION

FUNCTION trace : DINT
  VAR_IN_OUT log : DINT; END_VAR
  VAR_INPUT id : DINT; END_VAR
  log := log * 10 + id;
  trace := id;
END_FUNCTION
";

/// Runs a program of `variables` and `body` for one scan and asserts each
/// `(name, value)` of `expected`.
fn assert_main(variables: &str, body: &str, expected: &[(&str, i64)]) {
    let source =
        format!("{DECLARATIONS}\nPROGRAM main\n  VAR {variables} END_VAR\n{body}\nEND_PROGRAM\n");
    assert_run_with(&source, &CompilerOptions::default(), expected);
}

/// A middle input is compared with both neighbours but evaluated once: a
/// second call of `next` would return 2, and `2 < 2` is FALSE.
#[spec_test(REQ_KF_codegen_004)]
#[rstest]
#[case::called_once("n : DINT; q : BOOL;", "q := LT(0, next(n), 2);", &[("n", 1), ("q", 1)])]
#[case::each_middle_once(
    "n : DINT; q : BOOL;",
    "q := LT(0, next(n), next(n), 3);",
    &[("n", 2), ("q", 1)]
)]
#[case::inputs_in_order(
    "log : DINT; q : BOOL;",
    "q := GT(trace(log, 3), trace(log, 2), trace(log, 1));",
    &[("log", 321), ("q", 1)]
)]
// Every input is evaluated, however the first comparison comes out.
#[case::no_short_circuit(
    "log : DINT; q : BOOL;",
    "q := GT(trace(log, 1), trace(log, 2), trace(log, 3));",
    &[("log", 123), ("q", 0)]
)]
#[case::in_condition(
    "n : DINT; q : BOOL;",
    "IF LT(0, next(n), 2) THEN q := TRUE; END_IF;",
    &[("n", 1), ("q", 1)]
)]
// A loop's condition keeps the middle input of each of its evaluations.
#[case::in_loop_condition(
    "n : DINT; k : DINT;",
    "WHILE LT(0, next(n), 4) DO k := k + 1; END_WHILE;",
    &[("n", 4), ("k", 3)]
)]
fn end_to_end_when_middle_input_has_effect_then_evaluated_once(
    #[case] variables: &str,
    #[case] body: &str,
    #[case] expected: &[(&str, i64)],
) {
    assert_main(variables, body, expected);
}

/// Each type an input is compared at, with a middle input that is read
/// again and one kept in a temporary.
#[rstest]
#[case::dint_read_again("x : DINT := 2; q : BOOL;", "q := GT(3, x, 1);", 1)]
#[case::dint_kept("x : DINT := 3; y : DINT := 4; q : BOOL;", "q := LT(1, x + y, 8);", 1)]
#[case::dint_kept_fails("x : DINT := 3; y : DINT := 4; q : BOOL;", "q := LT(1, x + y, 7);", 0)]
#[case::int_kept("x : INT := 3; q : BOOL;", "q := LT(x, x * 2, 7);", 1)]
#[case::ulint_kept("x : ULINT := 5; q : BOOL;", "q := GE(10, x + 5, x);", 1)]
#[case::lreal_kept("r : LREAL := 1.5; q : BOOL;", "q := LT(1.0, r * 2.0, 5.0);", 1)]
#[case::real_kept("r : REAL := 1.5; q : BOOL;", "q := LT(1.0, r * 2.0, 3.0);", 0)]
#[case::time_read_again("t : TIME := T#2s; q : BOOL;", "q := LT(T#1s, t, T#3s);", 1)]
#[case::time_kept("t : TIME := T#2s; q : BOOL;", "q := LT(T#1s, t + T#2s, T#3s);", 0)]
#[case::bool_kept("a : BOOL := TRUE; q : BOOL;", "q := EQ(TRUE, a AND a, TRUE);", 1)]
#[case::bool_ordered("a : BOOL; q : BOOL;", "q := GE(TRUE, a, FALSE);", 1)]
#[case::string_literals("s : STRING := 'b'; q : BOOL;", "q := GT('c', s, 'a');", 1)]
#[case::strings_equal("s : STRING := 'b'; q : BOOL;", "q := EQ(s, s, s);", 1)]
#[case::string_not_in_order("s : STRING := 'd'; q : BOOL;", "q := GT('c', s, 'a');", 0)]
#[case::eight_inputs("q : BOOL;", "q := LE(1, 2, 2, 3, 5, 8, 13, 21);", 1)]
fn end_to_end_when_extensible_comparison_of_type_then_each_input_compared_with_next(
    #[case] variables: &str,
    #[case] body: &str,
    #[case] expected: i64,
) {
    assert_main(variables, body, &[("q", expected)]);
}

/// A middle input is kept in a temporary of whichever body compares it: a
/// function's, a function block's and a method's, as a program's.
#[rstest]
#[case::within(3, 1)]
#[case::beyond(4, 0)]
fn end_to_end_when_comparison_in_function_block_and_method_then_kept_in_each(
    #[case] x: i64,
    #[case] within: i64,
) {
    let source = format!(
        "
FUNCTION f_within : BOOL
  VAR_INPUT x : DINT; END_VAR
  f_within := LT(1, x * 2, 7);
END_FUNCTION

FUNCTION_BLOCK Fb
  VAR_INPUT x : DINT; END_VAR
  VAR_OUTPUT q : BOOL; END_VAR
  METHOD m_within : BOOL
    VAR_INPUT y : DINT; END_VAR
    m_within := LT(1, y * 2, 7);
  END_METHOD
  q := LT(1, x * 2, 7);
END_FUNCTION_BLOCK

PROGRAM main
  VAR inst : Fb; in_function : BOOL; in_block : BOOL; in_method : BOOL; END_VAR
  in_function := f_within({x});
  inst(x := {x});
  in_block := inst.q;
  in_method := inst.m_within({x});
END_PROGRAM
"
    );
    assert_run_with(
        &source,
        &CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        &[
            ("in_function", within),
            ("in_block", within),
            ("in_method", within),
        ],
    );
}
