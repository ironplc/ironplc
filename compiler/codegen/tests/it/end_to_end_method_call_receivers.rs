//! End-to-end tests for a method call whose receiver follows fields: the
//! instance a field holds (`a.drive.M()`), to any depth, from a program and
//! from the body of the block that holds it. A receiver through a pointer or
//! a reference compiles once function block fields are addressed in place
//! (issue 2120); until then it is P9999.

use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::{assert_run_with, try_parse_and_compile};

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// `FB_Motor` counts, `FB_Fast` extends it, `FB_Axis` holds one of each, and
/// `FB_Line` holds an axis and calls through it in its body.
const BLOCKS: &str = "
FUNCTION_BLOCK FB_Motor
VAR
    n : DINT;
END_VAR
METHOD Bump
VAR_INPUT
    amount : DINT;
END_VAR
    n := n + amount;
END_METHOD
METHOD Count : DINT
    Count := n;
END_METHOD
METHOD Read
VAR_OUTPUT
    value : DINT;
END_VAR
    value := n;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Fast EXTENDS FB_Motor
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Axis
VAR
    drive : FB_Motor;
    fast : FB_Fast;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Line
VAR
    axis : FB_Axis;
END_VAR
    axis.drive.Bump(amount := 100);
END_FUNCTION_BLOCK
";

fn program(locals: &str, body: &str) -> String {
    format!(
        "{BLOCKS}
PROGRAM main
VAR
    a : FB_Axis;
    line : FB_Line;
    r : DINT;
    {locals}
END_VAR
{body}
END_PROGRAM"
    )
}

#[test]
fn end_to_end_when_method_called_on_field_of_instance_then_mutates_held_instance() {
    let source = program(
        "",
        "a.drive.Bump(amount := 2); a.drive.Bump(amount := 3); r := a.drive.Count();",
    );

    assert_run_with(&source, &twincat(), &[("r", 5i64)]);
}

#[test]
fn end_to_end_when_method_on_field_is_operand_then_result_used() {
    let source = program(
        "",
        "a.drive.Bump(amount := 4); r := a.drive.Count() * 10 + 1;",
    );

    assert_run_with(&source, &twincat(), &[("r", 41i64)]);
}

#[test]
fn end_to_end_when_fields_of_one_instance_called_then_each_keeps_its_own_state() {
    let source = program(
        "s : DINT;",
        "a.drive.Bump(amount := 1); a.fast.Bump(amount := 7); r := a.drive.Count(); s := a.fast.Count();",
    );

    assert_run_with(&source, &twincat(), &[("r", 1i64), ("s", 7i64)]);
}

#[test]
fn end_to_end_when_inherited_method_called_on_field_then_runs_base_method() {
    let source = program("", "a.fast.Bump(amount := 6); r := a.fast.Count();");

    assert_run_with(&source, &twincat(), &[("r", 6i64)]);
}

#[test]
fn end_to_end_when_method_with_output_called_on_field_then_output_stored() {
    let source = program("", "a.drive.Bump(amount := 9); a.drive.Read(value => r);");

    assert_run_with(&source, &twincat(), &[("r", 9i64)]);
}

#[test]
fn end_to_end_when_method_called_two_fields_deep_then_mutates_innermost_instance() {
    let source = program(
        "",
        "line.axis.drive.Bump(amount := 5); r := line.axis.drive.Count();",
    );

    assert_run_with(&source, &twincat(), &[("r", 5i64)]);
}

#[test]
fn end_to_end_when_block_body_calls_method_on_field_of_its_field_then_mutates_it() {
    let source = program("", "line(); line(); r := line.axis.drive.Count();");

    assert_run_with(&source, &twincat(), &[("r", 200i64)]);
}

/// The code of the problem compiling `body` reports.
fn compile_error(locals: &str, body: &str) -> String {
    try_parse_and_compile(&program(locals, body), &twincat())
        .expect_err("expected the call not to compile")
        .code
}

#[test]
fn end_to_end_when_method_called_through_pointer_then_p9999() {
    assert_eq!(
        "P9999",
        compile_error(
            "m : FB_Motor; p : POINTER TO FB_Motor;",
            "p := ADR(m); p^.Bump(amount := 1);"
        )
    );
}

#[test]
fn end_to_end_when_method_through_pointer_in_expression_then_p9999() {
    assert_eq!(
        "P9999",
        compile_error(
            "m : FB_Motor; p : POINTER TO FB_Motor;",
            "p := ADR(m); r := p^.Count();"
        )
    );
}

#[test]
fn end_to_end_when_method_called_through_element_of_array_of_pointers_then_p9999() {
    assert_eq!(
        "P9999",
        compile_error(
            "m : FB_Motor; ps : ARRAY[1..2] OF POINTER TO FB_Motor;",
            "ps[1] := ADR(m); ps[1]^.Bump(amount := 1);"
        )
    );
}

#[test]
fn end_to_end_when_method_called_through_reference_to_then_p9999() {
    assert_eq!(
        "P9999",
        compile_error(
            "m : FB_Motor; rf : REFERENCE TO FB_Motor;",
            "rf REF= m; rf.Bump(amount := 1);"
        )
    );
}
