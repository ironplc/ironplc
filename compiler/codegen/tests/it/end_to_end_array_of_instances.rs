//! End-to-end tests of an array of function block instances
//! (`arr : ARRAY[1..3] OF CNT`) in a program's `VAR` and `VAR_TEMP` and in
//! `VAR_GLOBAL`: each element is an instance with state of its own, which a
//! call of the element (`arr[i](...)`), a read or write of one of its fields
//! (`arr[i].q`) and a call of one of its methods (`arr[i].M()`) act on
//! (REQ-LOW-codegen-231). A subscript outside the array traps before the
//! element is touched (REQ-LOW-codegen-099). An array of instances that a
//! function block's fields hold is tested in
//! `end_to_end_array_of_instances_held.rs`. An array of instances in a
//! function's or a method's variables or a function block's `VAR_TEMP` is
//! not laid out yet, and a copy of a whole array or of one element is not
//! compiled yet (P9999).

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::{assert_run_with, run_scans, try_parse_and_compile, FromValue, Snapshot};

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// A block that adds its input to its output on every call, and whose
/// method adds ten.
const CNT: &str = "
FUNCTION_BLOCK CNT
VAR_INPUT inc : INT := 1; END_VAR
VAR_OUTPUT q : INT; END_VAR
METHOD Bump : INT
    q := q + 10;
    Bump := q;
END_METHOD
    q := q + inc;
END_FUNCTION_BLOCK
";

/// `CNT` and a program that declares `locals` and runs `body`.
fn program(locals: &str, body: &str) -> String {
    format!(
        "{CNT}
PROGRAM main
VAR
    {locals}
END_VAR
{body}
END_PROGRAM"
    )
}

/// Runs `source` for two scans and returns what `names` read after each.
fn two_scans<T: FromValue>(source: &str, names: &[&str]) -> [Vec<T>; 2] {
    let mut after = [Vec::new(), Vec::new()];
    run_scans(source, &twincat(), |session| {
        for (time_us, values) in [0, 1000].into_iter().zip(after.iter_mut()) {
            session.scan(time_us).unwrap();
            *values = names.iter().map(|name| session.read_as(name)).collect();
        }
    });
    after
}

/// The code `source` fails to compile with.
fn compile_error(source: &str) -> String {
    try_parse_and_compile(source, &twincat())
        .expect_err("the source does not compile")
        .code
}

#[test]
fn end_to_end_when_elements_called_in_loop_then_each_keeps_its_state() {
    let source = program(
        "arr : ARRAY[1..3] OF CNT; i : INT; total : INT;",
        "FOR i := 1 TO 3 DO
    arr[i](inc := i);
END_FOR;
total := arr[1].q + arr[2].q + arr[3].q;",
    );

    assert_eq!(two_scans::<i64>(&source, &["total"]), [vec![6], vec![12]]);
}

#[test]
fn end_to_end_when_two_dimensional_array_then_subscripts_select_element() {
    let source = program(
        "grid : ARRAY[1..2, 0..1] OF CNT; i : INT; j : INT; r : INT; s : INT;",
        "FOR i := 1 TO 2 DO
    FOR j := 0 TO 1 DO
        grid[i, j](inc := i * 10 + j);
    END_FOR;
END_FOR;
r := grid[2, 1].q;
s := grid[1, 0].q;",
    );

    assert_run_with(&source, &twincat(), &[("r", 21i64), ("s", 10)]);
}

#[test]
fn end_to_end_when_elements_have_initial_values_then_each_starts_with_its_own() {
    let source = program(
        "arr : ARRAY[1..3] OF CNT := [(inc := 5), (inc := 7)]; r : INT;",
        "arr[1](); arr[2](); arr[3]();
r := arr[1].q + arr[2].q * 10 + arr[3].q * 100;",
    );

    // The third element takes its block's starting value, `inc := 1`.
    assert_run_with(&source, &twincat(), &[("r", 175i64)]);
}

#[test]
fn end_to_end_when_field_of_element_written_then_call_reads_it() {
    let source = program(
        "arr : ARRAY[1..2] OF CNT; r : INT; other : INT;",
        "arr[2].inc := 3;
arr[2]();
r := arr[2].q;
other := arr[1].q;",
    );

    assert_run_with(&source, &twincat(), &[("r", 3i64), ("other", 0)]);
}

#[test]
fn end_to_end_when_method_called_on_element_then_acts_on_that_element() {
    let source = program(
        "arr : ARRAY[1..2] OF CNT; i : INT := 2; r : INT; other : INT;",
        "r := arr[i].Bump();
other := arr[1].q;",
    );

    assert_run_with(&source, &twincat(), &[("r", 10i64), ("other", 0)]);
}

/// REQ-LOW-lowering-230: the output goes to the element the call ran, though
/// it writes the variable the subscript read.
#[test]
fn end_to_end_when_output_written_to_subscript_then_element_called_keeps_output() {
    let source = program(
        "arr : ARRAY[1..9] OF CNT; i : INT := 1; r : INT; other : INT;",
        "arr[i](inc := 5, q => i);
r := arr[1].q;
other := arr[5].q;",
    );

    assert_run_with(&source, &twincat(), &[("i", 5i64), ("r", 5), ("other", 0)]);
}

#[test]
fn end_to_end_when_array_of_r_trig_then_each_detects_its_own_edge() {
    let source = program(
        "edges : ARRAY[1..2] OF R_TRIG; first : BOOL; second : BOOL;",
        "edges[2](CLK := TRUE);
first := edges[1].Q;
second := edges[2].Q;",
    );

    // The rising edge is seen once, on the first scan.
    assert_eq!(
        two_scans::<i64>(&source, &["first", "second"]),
        [vec![0, 1], vec![0, 0]]
    );
}

#[test]
fn end_to_end_when_array_of_ton_then_element_times_on() {
    let source = program(
        "timers : ARRAY[1..2] OF TON; done : BOOL; idle : BOOL;",
        "timers[2](IN := TRUE, PT := T#1ms);
done := timers[2].Q;
idle := timers[1].Q;",
    );

    assert_eq!(
        two_scans::<i64>(&source, &["done", "idle"]),
        [vec![0, 0], vec![1, 0]]
    );
}

#[test]
fn end_to_end_when_global_array_of_instances_then_elements_keep_state() {
    let source = format!(
        "{CNT}
VAR_GLOBAL
    g : ARRAY[0..1] OF CNT;
END_VAR
PROGRAM main
VAR
    r : INT;
    (* Lowering lowers a block's body only when a POU declares an
       instance of it, not a global alone (issue 2936), so `CNT` is
       declared here too. *)
    unused : CNT;
END_VAR
g[1](inc := 4);
r := g[1].q + g[0].q * 100;
END_PROGRAM"
    );

    assert_eq!(two_scans::<i64>(&source, &["r"]), [vec![4], vec![8]]);
}

/// REQ-LOW-codegen-202: an array of instances in a program's `VAR_TEMP`
/// starts again on every scan, each element with its starting values.
#[test]
fn end_to_end_when_array_in_var_temp_then_elements_start_again_each_scan() {
    let source = format!(
        "{CNT}
PROGRAM main
VAR_TEMP
    t : ARRAY[1..2] OF CNT;
END_VAR
VAR
    x : INT;
END_VAR
t[2](inc := 5);
x := x + t[2].q + t[1].inc * 100;
END_PROGRAM"
    );

    assert_eq!(two_scans::<i64>(&source, &["x"]), [vec![105], vec![210]]);
}

/// REQ-LOW-codegen-099: a subscript outside the array traps before the
/// element is called or read.
#[test]
fn end_to_end_when_subscript_out_of_bounds_then_traps_before_call() {
    for statement in ["arr[i](inc := 1);", "r := arr[i].q;", "r := arr[i].Bump();"] {
        let source = program(
            "arr : ARRAY[1..3] OF CNT; i : INT := 4; r : INT; before : BOOL; after : BOOL;",
            &format!("before := TRUE; {statement} after := TRUE;"),
        );

        let (snapshot, fault) = Snapshot::try_run(&source, &twincat());

        assert_eq!(
            fault.map(|fault| fault.trap.v_code()),
            Some("V4005"),
            "{statement}"
        );
        assert_eq!(snapshot.read_as::<i32>("before"), 1, "{statement}");
        assert_eq!(snapshot.read_as::<i32>("after"), 0, "{statement}");
    }
}

#[test]
fn end_to_end_when_array_of_instances_in_function_block_var_temp_then_p9999() {
    let source = format!(
        "{CNT}
FUNCTION_BLOCK HOLDER
VAR_TEMP arr : ARRAY[1..2] OF CNT; END_VAR
    arr[1]();
END_FUNCTION_BLOCK
PROGRAM main
VAR h : HOLDER; END_VAR
h();
END_PROGRAM"
    );

    assert_eq!(compile_error(&source), "P9999");
}

#[test]
fn end_to_end_when_array_of_instances_in_function_then_p9999() {
    let source = format!(
        "{CNT}
FUNCTION F : INT
VAR arr : ARRAY[1..2] OF CNT; END_VAR
    arr[1]();
    F := arr[1].q;
END_FUNCTION
PROGRAM main
VAR r : INT; END_VAR
r := F();
END_PROGRAM"
    );

    assert_eq!(compile_error(&source), "P9999");
}

#[rstest]
#[case::whole_array("a := b;")]
#[case::element_to_element("a[1] := b[2];")]
#[case::element_to_instance("c := a[1];")]
fn end_to_end_when_array_of_instances_copied_then_p9999(#[case] statement: &str) {
    let source = program(
        "a : ARRAY[1..2] OF CNT; b : ARRAY[1..2] OF CNT; c : CNT;",
        statement,
    );

    assert_eq!(compile_error(&source), "P9999");
}
