//! A `VAR_IN_OUT CONSTANT` parameter (`--allow-in-out-constant`) of a
//! function receives the caller's variable as a `VAR_IN_OUT` parameter
//! does, and the function reads it. A `VAR_IN_OUT` of a function block or
//! a method is not compiled yet, with or without `CONSTANT`.

use ironplc_parser::options::CompilerOptions;

use crate::common::Snapshot;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_in_out_constant: true,
        ..CompilerOptions::default()
    }
}

#[test]
fn end_to_end_when_function_reads_in_out_constant_then_caller_gets_value() {
    let source = "
FUNCTION Twice : INT
VAR_IN_OUT CONSTANT
    x : INT;
END_VAR
    Twice := x * 2;
END_FUNCTION
PROGRAM main
VAR
    a : INT := 21;
    r : INT;
END_VAR
    r := Twice(x := a);
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options());

    assert_eq!(snapshot.read_as::<i32>("r"), 42);
    assert_eq!(snapshot.read_as::<i32>("a"), 21);
}

#[test]
fn end_to_end_when_in_out_constant_passed_on_to_in_out_constant_then_value_reaches_callee() {
    let source = "
FUNCTION Inner : INT
VAR_IN_OUT CONSTANT
    x : INT;
END_VAR
    Inner := x + 1;
END_FUNCTION
FUNCTION Outer : INT
VAR_IN_OUT CONSTANT
    y : INT;
END_VAR
    Outer := Inner(x := y) * 10;
END_FUNCTION
PROGRAM main
VAR
    a : INT := 4;
    r : INT;
END_VAR
    r := Outer(y := a);
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options());

    assert_eq!(snapshot.read_as::<i32>("r"), 50);
}
