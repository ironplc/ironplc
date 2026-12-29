//! End-to-end tests of an array of function block instances that a field of
//! a function block holds (`VAR arr : ARRAY[1..3] OF CNT; END_VAR` in a
//! block): each instance of the block holds an array of its own, laid out in
//! the instance's run after its fields, whose elements the block's body and
//! methods call, read and write through the field's copy slot
//! (REQ-LOW-codegen-232). A copy of an instance of such a block is not
//! compiled yet (P9999).

use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::{assert_run_with, run_scans, try_parse_and_compile, FromValue, Snapshot};

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// `CNT` adds its input to its output on every call, and its method adds
/// ten. `HOLDER` holds three of them, the first starting at `inc := 2`,
/// calls each, sums their outputs into `r`, and calls the third's method
/// from a method of its own into `m`.
const BLOCKS: &str = "
FUNCTION_BLOCK CNT
VAR_INPUT inc : INT := 1; END_VAR
VAR_OUTPUT q : INT; END_VAR
METHOD Bump : INT
    q := q + 10;
    Bump := q;
END_METHOD
    q := q + inc;
END_FUNCTION_BLOCK

FUNCTION_BLOCK HOLDER
VAR arr : ARRAY[1..3] OF CNT := [(inc := 2)]; i : INT; END_VAR
VAR_OUTPUT r : INT; m : INT; END_VAR
METHOD Poke : INT
    Poke := arr[3].Bump();
END_METHOD
    FOR i := 1 TO 3 DO
        arr[i]();
    END_FOR;
    r := arr[1].q + arr[2].q * 10 + arr[3].q * 100;
    m := Poke();
END_FUNCTION_BLOCK
";

/// `BLOCKS` and a program that declares `locals` and runs `body`.
fn program(locals: &str, body: &str) -> String {
    format!(
        "{BLOCKS}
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

#[test]
fn end_to_end_when_block_holds_array_then_each_instance_keeps_its_own_elements() {
    let source = program(
        "h1 : HOLDER; h2 : HOLDER; a : INT; b : INT; c : INT;",
        "h1(); h1(); h2();
a := h1.r; b := h2.r; c := h1.m;",
    );

    // `h1` runs twice a scan and `h2` once; each instance's elements count
    // on their own, from their starting values.
    assert_eq!(
        two_scans::<i64>(&source, &["a", "b", "c"]),
        [vec![1224, 112, 22], vec![3448, 1224, 44]]
    );
}

#[test]
fn end_to_end_when_held_instance_holds_array_then_elements_reached_through_it() {
    let source = format!(
        "{BLOCKS}
FUNCTION_BLOCK OUTER
VAR inner : HOLDER; END_VAR
VAR_OUTPUT r : INT; END_VAR
    inner();
    r := inner.r;
END_FUNCTION_BLOCK

PROGRAM main
VAR o : OUTER; r : INT; END_VAR
o();
r := o.r;
END_PROGRAM"
    );

    assert_run_with(&source, &twincat(), &[("r", 112i64)]);
}

/// TcUnit's `FB_TestSuite` shape: an array of `R_TRIG` a block holds, one
/// element of it called each time the block runs.
#[test]
fn end_to_end_when_block_holds_array_of_r_trig_then_each_detects_its_own_edge() {
    let source = "
FUNCTION_BLOCK SUITE
VAR triggers : ARRAY[1..2] OF R_TRIG; END_VAR
VAR_INPUT k : INT; END_VAR
VAR_OUTPUT edge : BOOL; other : BOOL; END_VAR
    triggers[k](CLK := TRUE);
    edge := triggers[k].Q;
    other := triggers[3 - k].Q;
END_FUNCTION_BLOCK

PROGRAM main
VAR s : SUITE; edge : BOOL; other : BOOL; END_VAR
s(k := 2);
edge := s.edge;
other := s.other;
END_PROGRAM";

    // The rising edge is seen once, on the first scan.
    assert_eq!(
        two_scans::<i64>(source, &["edge", "other"]),
        [vec![1, 0], vec![0, 0]]
    );
}

#[test]
fn end_to_end_when_function_declares_holder_then_its_array_starts_again_each_call() {
    let source = "
FUNCTION_BLOCK CNT
VAR_INPUT inc : INT; END_VAR
VAR_OUTPUT q : INT; END_VAR
    q := q + inc;
END_FUNCTION_BLOCK

FUNCTION_BLOCK HOLDER
VAR arr : ARRAY[1..2] OF CNT; END_VAR
VAR_OUTPUT r : INT; END_VAR
    arr[1](inc := 5);
    arr[2](inc := 1);
    r := arr[1].q * 10 + arr[2].q;
END_FUNCTION_BLOCK

FUNCTION F : INT
VAR h : HOLDER; END_VAR
    h();
    h();
    F := h.r;
END_FUNCTION

PROGRAM main
VAR x : INT; y : INT; END_VAR
x := F();
y := F();
END_PROGRAM";

    assert_eq!(
        two_scans::<i64>(source, &["x", "y"]),
        [vec![102, 102], vec![102, 102]]
    );
}

/// REQ-LOW-codegen-099: a subscript outside the array traps in the body
/// that holds it, before the element is called.
#[test]
fn end_to_end_when_held_array_subscript_out_of_bounds_then_traps() {
    let source = "
FUNCTION_BLOCK CNT
VAR_OUTPUT q : INT; END_VAR
    q := q + 1;
END_FUNCTION_BLOCK

FUNCTION_BLOCK HOLDER
VAR arr : ARRAY[1..2] OF CNT; END_VAR
VAR_INPUT k : INT; END_VAR
    arr[k]();
END_FUNCTION_BLOCK

PROGRAM main
VAR h : HOLDER; before : BOOL; after : BOOL; END_VAR
before := TRUE;
h(k := 3);
after := TRUE;
END_PROGRAM";

    let (snapshot, fault) = Snapshot::try_run(source, &twincat());

    assert_eq!(fault.map(|fault| fault.trap.v_code()), Some("V4005"));
    assert_eq!(snapshot.read_as::<i32>("before"), 1);
    assert_eq!(snapshot.read_as::<i32>("after"), 0);
}

/// Copying the field's slot would make the destination's array the
/// source's, so the copy is not compiled yet.
#[test]
fn end_to_end_when_holder_copied_then_p9999() {
    let source = program("h1 : HOLDER; h2 : HOLDER;", "h1(); h2 := h1;");

    let code = try_parse_and_compile(&source, &twincat())
        .expect_err("the copy does not compile")
        .code;

    assert_eq!(code, "P9999");
}
