//! A function declared without a return type
//! (`--allow-function-without-return-type`, REQ-LOW-lowering-226,
//! REQ-LOW-codegen-226) runs when a statement calls it: its in-outs and
//! outputs reach their targets, an early `RETURN` leaves it, and its `CALL`
//! leaves nothing on the stack for the statement to discard.

use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::Snapshot;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_function_call_statement: true,
        allow_function_without_return_type: true,
        ..CompilerOptions::default()
    }
}

/// Functions without a return type: one that counts its calls in an
/// in-out, one that writes an output, one that leaves early, and one that
/// calls another.
const FUNCTIONS: &str = "
FUNCTION Bump
VAR_IN_OUT n : INT; END_VAR
    n := n + 1;
END_FUNCTION
FUNCTION Split
VAR_INPUT x : INT; END_VAR
VAR_OUTPUT high : INT; low : INT; END_VAR
    high := x / 10;
    low := x MOD 10;
END_FUNCTION
FUNCTION BumpBelow
VAR_INPUT limit : INT; END_VAR
VAR_IN_OUT n : INT; END_VAR
    IF n >= limit THEN
        RETURN;
    END_IF;
    n := n + 1;
END_FUNCTION
FUNCTION BumpTwice
VAR_IN_OUT n : INT; END_VAR
    Bump(n);
    Bump(n := n);
END_FUNCTION
";

#[test]
fn end_to_end_when_function_without_return_type_called_then_effects_kept() {
    let source = format!(
        "{FUNCTIONS}
PROGRAM main
VAR
    count : INT;
    h : INT;
    l : INT;
    after : INT;
END_VAR
    Bump(count);
    BumpTwice(count);
    Split(x := 47, high => h, low => l);
    after := 1;
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &options());

    assert_eq!(snapshot.read_as::<i32>("count"), 3);
    assert_eq!(snapshot.read_as::<i32>("h"), 4);
    assert_eq!(snapshot.read_as::<i32>("l"), 7);
    assert_eq!(snapshot.read_as::<i32>("after"), 1);
}

#[test]
fn end_to_end_when_function_without_return_type_returns_early_then_rest_skipped() {
    let source = format!(
        "{FUNCTIONS}
PROGRAM main
VAR
    count : INT;
    i : INT;
END_VAR
    FOR i := 1 TO 10 DO
        BumpBelow(limit := 4, n := count);
    END_FOR;
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &options());

    assert_eq!(snapshot.read_as::<i32>("count"), 4);
}

/// The shape of TcUnit's `WRITE_PROTECTED_INT`, under the dialect TcUnit is
/// written for: no return type, a pointer input, and a body that writes
/// through it.
#[test]
fn end_to_end_when_twincat_function_without_return_type_writes_through_pointer_then_runs() {
    let source = "
FUNCTION WRITE_PROTECTED_INT
VAR_INPUT
    Ptr : POINTER TO INT;
    Value : INT;
END_VAR
    Ptr^ := Value;
END_FUNCTION
PROGRAM main
VAR
    target : INT;
END_VAR
    WRITE_PROTECTED_INT(Ptr := ADR(target), Value := 42);
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &CompilerOptions::from_dialect(Dialect::TwinCat));

    assert_eq!(snapshot.read_as::<i32>("target"), 42);
}
