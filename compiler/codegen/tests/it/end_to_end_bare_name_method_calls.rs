//! A call of the enclosing function block's own or inherited method by its
//! bare name runs as the call through `THIS^` it is (REQ-CB-analyzer-069).

use crate::common::assert_run_with;
use ironplc_parser::options::CompilerOptions;

fn opts_with_fb_inheritance() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    }
}

#[test]
fn end_to_end_when_body_calls_own_methods_by_bare_name_then_runs() {
    let source = "
FUNCTION_BLOCK FB_Base
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_M EXTENDS FB_Base
VAR_OUTPUT
    r : LREAL;
END_VAR
METHOD PRIVATE Sq : LREAL
VAR_INPUT
    x : LREAL;
END_VAR
    Sq := x * x;
END_METHOD
METHOD PRIVATE Check
VAR_INPUT
    a : LREAL;
    b : LREAL;
END_VAR
    r := a - b;
END_METHOD
    Check(1.0, Sq(2.0));
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_M;
    result : LREAL;
END_VAR
    m();
    result := m.r;
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("result", -3.0f64)]);
}

#[test]
fn end_to_end_when_method_calls_sibling_by_bare_name_then_runs() {
    let source = "
FUNCTION_BLOCK FB_Counter
VAR
    n : DINT;
END_VAR
METHOD Inc : DINT
    n := n + 1;
    Inc := n;
END_METHOD
METHOD Twice : DINT
    Inc();
    Twice := Inc() * 10;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    c : FB_Counter;
    r : DINT;
END_VAR
    r := c.Twice();
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 20i64)]);
}

#[test]
fn end_to_end_when_test_suite_calls_inherited_asserts_by_bare_name_then_runs() {
    let source = "
FUNCTION_BLOCK FB_TestSuite
VAR
    failures : INT;
    lastLength : INT;
END_VAR
METHOD AssertEquals_LREAL
VAR_INPUT
    Expected : LREAL;
    Actual : LREAL;
    Delta : LREAL;
    Message : STRING;
END_VAR
    IF ABS(Expected - Actual) > Delta THEN
        failures := failures + 1;
        lastLength := LEN(Message);
    END_IF;
END_METHOD
METHOD AssertTrue
VAR_INPUT
    Condition : BOOL;
    Message : STRING;
END_VAR
    IF NOT Condition THEN
        failures := failures + 1;
        lastLength := LEN(Message);
    END_IF;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_AstroTest EXTENDS FB_TestSuite
VAR_OUTPUT
    seenFailures : INT;
    seenLength : INT;
END_VAR
METHOD Jd : LREAL
VAR_INPUT
    day : LREAL;
END_VAR
    Jd := day + 2451545.0;
END_METHOD
    AssertEquals_LREAL(Expected := 2451546.0, Actual := Jd(1.0), Delta := 0.001,
        Message := 'Jd');
    AssertTrue(Condition := Jd(0.0) > 2451546.0, Message := 'epoch');
    seenFailures := failures;
    seenLength := lastLength;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    t : FB_AstroTest;
    f : INT;
    l : INT;
END_VAR
    t();
    f := t.seenFailures;
    l := t.seenLength;
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("f", 1i64), ("l", 5i64)],
    );
}

#[test]
fn end_to_end_when_method_and_function_share_name_then_bare_call_runs_method() {
    let source = "
FUNCTION Sq : LREAL
VAR_INPUT
    x : LREAL;
END_VAR
    Sq := 0.0;
END_FUNCTION

FUNCTION_BLOCK FB_M
VAR_OUTPUT
    r : LREAL;
END_VAR
METHOD Sq : LREAL
VAR_INPUT
    x : LREAL;
END_VAR
    Sq := x * x;
END_METHOD
    r := Sq(3.0);
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_M;
    fromFunction : LREAL;
    fromMethod : LREAL;
END_VAR
    m();
    fromMethod := m.r;
    fromFunction := Sq(3.0);
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("fromMethod", 9.0f64), ("fromFunction", 0.0f64)],
    );
}
