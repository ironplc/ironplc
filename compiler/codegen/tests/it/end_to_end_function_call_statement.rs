//! A statement that calls a function runs it for its effects and discards
//! its result (`--allow-function-call-statement`, REQ-LOW-lowering-223,
//! REQ-LOW-codegen-224): the function runs, its in-outs and outputs reach
//! their targets, and the value, string or structure it returns is dropped.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::Snapshot;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_function_call_statement: true,
        ..CompilerOptions::default()
    }
}

/// Functions that each count their calls in the in-out `n`, and return a
/// value, a string and a structure.
const FUNCTIONS: &str = "
TYPE Pair : STRUCT a : INT; b : INT; END_STRUCT; END_TYPE
FUNCTION Bump : INT
VAR_IN_OUT n : INT; END_VAR
    n := n + 1;
    Bump := n;
END_FUNCTION
FUNCTION Tag : STRING
VAR_IN_OUT n : INT; END_VAR
    n := n + 10;
    Tag := 'tag';
END_FUNCTION
FUNCTION MakePair : Pair
VAR_IN_OUT n : INT; END_VAR
    n := n + 100;
    MakePair.a := n;
END_FUNCTION
FUNCTION Split : INT
VAR_INPUT x : INT; END_VAR
VAR_OUTPUT high : INT; END_VAR
    high := x / 10;
    Split := x MOD 10;
END_FUNCTION
";

#[test]
fn end_to_end_when_function_called_as_statement_then_effects_kept_and_result_dropped() {
    let source = format!(
        "{FUNCTIONS}
PROGRAM main
VAR
    count : INT;
    h : INT;
    after : INT;
END_VAR
    Bump(count);
    Tag(count);
    MakePair(count);
    Split(x := 47, high => h);
    after := 1;
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &options());

    assert_eq!(snapshot.read_as::<i32>("count"), 111);
    assert_eq!(snapshot.read_as::<i32>("h"), 4);
    assert_eq!(snapshot.read_as::<i32>("after"), 1);
}

#[test]
fn end_to_end_when_function_called_as_statement_in_loop_then_runs_each_iteration() {
    let source = format!(
        "{FUNCTIONS}
PROGRAM main
VAR
    count : INT;
    i : INT;
END_VAR
    FOR i := 1 TO 5 DO
        Bump(count);
        Tag(count);
    END_FOR;
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &options());

    assert_eq!(snapshot.read_as::<i32>("count"), 55);
}

#[test]
fn end_to_end_when_standard_function_called_as_statement_then_nothing_changes() {
    let source = "
PROGRAM main
VAR
    x : INT := -3;
    after : INT;
END_VAR
    ABS(x);
    after := x;
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options());

    assert_eq!(snapshot.read_as::<i32>("x"), -3);
    assert_eq!(snapshot.read_as::<i32>("after"), -3);
}

/// The shape every TcUnit test has: `TEST('name');` with a `STRING(255)`
/// input, under the dialect TcUnit is written for.
#[test]
fn end_to_end_when_twincat_calls_function_with_string_input_as_statement_then_runs() {
    let source = "
FUNCTION F_T : BOOL
VAR_INPUT s : STRING(255); END_VAR
VAR_IN_OUT n : INT; END_VAR
    n := n + LEN(s);
    F_T := TRUE;
END_FUNCTION
PROGRAM main
VAR
    count : INT;
END_VAR
    F_T('abc', count);
    F_T(s := 'de', n := count);
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &CompilerOptions::from_dialect(Dialect::TwinCat));

    assert_eq!(snapshot.read_as::<i32>("count"), 5);
}

/// An untyped literal nested in an argument is compiled as it is when the
/// call's result is used.
#[rstest]
#[case::conversion("Accumulate(x := DINT_TO_UDINT(4), total := t);", 4)]
#[case::conversion_of_expression("Accumulate(x := DINT_TO_UDINT(4 + 1), total := t);", 5)]
#[case::nested_call("Accumulate(x := Twice(DINT_TO_UDINT(4)), total := t);", 8)]
#[case::one_type_inputs("Accumulate(x := MAX(4, 5), total := t);", 5)]
#[case::subscript("Accumulate(x := values[2], total := t);", 30)]
#[case::output_subscript("Give(x := 7, y => values[2]); t := values[2];", 7)]
fn end_to_end_when_statement_call_nests_literal_then_argument_passed(
    #[case] statement: &str,
    #[case] expected: u32,
) {
    let source = format!(
        "
FUNCTION Twice : UDINT
VAR_INPUT x : UDINT; END_VAR
    Twice := x * 2;
END_FUNCTION
FUNCTION Accumulate : UDINT
VAR_INPUT x : UDINT; END_VAR
VAR_IN_OUT total : UDINT; END_VAR
    total := total + x;
    Accumulate := total;
END_FUNCTION
FUNCTION Give : UDINT
VAR_INPUT x : UDINT; END_VAR
VAR_OUTPUT y : UDINT; END_VAR
    y := x;
    Give := x;
END_FUNCTION
PROGRAM main
VAR
    t : UDINT;
    values : ARRAY[0..2] OF UDINT := [10, 20, 30];
END_VAR
    {statement}
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &options());

    assert_eq!(snapshot.read_as::<u32>("t"), expected);
}
