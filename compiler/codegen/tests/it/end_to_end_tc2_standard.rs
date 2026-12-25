//! End-to-end tests of the `Tc2_Standard` library definition: a TwinCAT
//! program that calls its functions and function blocks with Beckhoff's
//! input names runs the compiler's own operations
//! (`specs/design/base-sets-and-library-definitions.md`, and the test
//! vectors of `specs/design/library-interfaces/tc2-standard.md`).

use ironplc_parser::options::{CompilerOptions, Profile};

use crate::common::{Snapshot, Value};

/// Runs one scan of `source` under the `twincat` dialect, whose programs the
/// test helpers analyze with `Tc2_Standard` activated.
fn run(source: &str) -> Snapshot {
    Snapshot::run(source, &CompilerOptions::from_profile(Profile::TwinCat))
}

fn text(s: &str) -> Value {
    Value::Str(s.to_string())
}

#[spec_test_macro::spec_test(REQ_BSD_codegen_002)]
fn end_to_end_when_len_and_concat_by_vendor_names_then_computes() {
    let snapshot = run("PROGRAM main
VAR n : INT; s : STRING; END_VAR
n := LEN(STR := 'Hello');
s := CONCAT(STR1 := 'Iron', STR2 := 'PLC');
END_PROGRAM");

    assert_eq!(snapshot.read_as::<i32>("n"), 5);
    assert_eq!(snapshot.read("s"), text("IronPLC"));
}

/// `Tc2_Standard`'s strings are `STRING(255)`: a longer argument is cut to
/// 255 characters before `LEN` sees it, and `CONCAT` returns at most 255.
#[spec_test_macro::spec_test(REQ_BSD_codegen_003)]
fn end_to_end_when_strings_longer_than_255_then_cut_to_255() {
    let a = "a".repeat(200);
    let b = "b".repeat(200);
    let snapshot = run(&format!(
        "PROGRAM main
VAR s : STRING(300); x : STRING(200) := '{a}'; y : STRING(200) := '{b}'; joined : STRING(500); n : INT; m : INT; END_VAR
s := CONCAT(x, x);
s := CONCAT(STR1 := s, STR2 := x);
n := LEN(STR := s);
joined := CONCAT(STR1 := x, STR2 := y);
m := LEN(STR := joined);
END_PROGRAM"
    ));

    assert_eq!(snapshot.read_as::<i32>("n"), 255);
    assert_eq!(snapshot.read_as::<i32>("m"), 255);
    assert_eq!(
        snapshot.read("joined"),
        text(&format!("{a}{}", "b".repeat(55)))
    );
}

#[test]
fn end_to_end_when_documentation_examples_then_their_results() {
    let snapshot = run("PROGRAM main
VAR
    len : INT; find : INT; wlen : INT;
    concat : STRING; delete : STRING; insert : STRING; left : STRING;
    mid : STRING; replace : STRING; right : STRING; wmid : WSTRING;
END_VAR
len := LEN('SUSI');
concat := CONCAT('SUSI', 'WILLI');
delete := DELETE('SUXYSI', 2, 3);
find := FIND('SUXYSI', 'XY');
insert := INSERT('SUSI', 'XY', 2);
left := LEFT('SUSI', 3);
mid := MID('SUSI', 2, 2);
replace := REPLACE('SUXYSI', 'K', 2, 2);
right := RIGHT('SUSI', 3);
wlen := WLEN(\"SUSI\");
wmid := WMID(\"SUSI\", 2, 2);
END_PROGRAM");

    assert_eq!(snapshot.read_as::<i32>("len"), 4);
    assert_eq!(snapshot.read("concat"), text("SUSIWILLI"));
    assert_eq!(snapshot.read("delete"), text("SUSI"));
    assert_eq!(snapshot.read_as::<i32>("find"), 3);
    assert_eq!(snapshot.read("insert"), text("SUXYSI"));
    assert_eq!(snapshot.read("left"), text("SUS"));
    assert_eq!(snapshot.read("mid"), text("US"));
    assert_eq!(snapshot.read("replace"), text("SKYSI"));
    assert_eq!(snapshot.read("right"), text("USI"));
    assert_eq!(snapshot.read_as::<i32>("wlen"), 4);
    assert_eq!(snapshot.read("wmid"), text("US"));
}

#[test]
fn end_to_end_when_bistables_by_vendor_names_then_set_and_reset_dominate() {
    let snapshot = run("PROGRAM main
VAR rs : RS; sr : SR; rs_q : BOOL; sr_q : BOOL; END_VAR
rs(SET := TRUE, RESET1 := TRUE);
sr(SET1 := TRUE, RESET := TRUE);
rs_q := rs.Q1;
sr_q := sr.Q1;
END_PROGRAM");

    assert_eq!(snapshot.read("rs_q"), Value::Bool(false));
    assert_eq!(snapshot.read("sr_q"), Value::Bool(true));
}

#[test]
fn end_to_end_when_word_counter_loaded_above_largest_int_then_holds_it() {
    let snapshot = run("PROGRAM main
VAR down : CTD; cv : WORD; q : BOOL; END_VAR
down(CD := FALSE, LOAD := TRUE, PV := 50000);
cv := down.CV;
q := down.Q;
END_PROGRAM");

    assert_eq!(snapshot.read_as::<i32>("cv"), 50000);
    assert_eq!(snapshot.read("q"), Value::Bool(false));
}

#[test]
fn end_to_end_when_counter_counts_up_by_vendor_names_then_counts() {
    let snapshot = run("PROGRAM main
VAR up : CTU; cv : WORD; q : BOOL; END_VAR
up(CU := TRUE, RESET := FALSE, PV := 1);
cv := up.CV;
q := up.Q;
END_PROGRAM");

    assert_eq!(snapshot.read_as::<i32>("cv"), 1);
    assert_eq!(snapshot.read("q"), Value::Bool(true));
}
