//! A call through `THIS^` or `SUPER^` runs the method on the instance the
//! calling body runs on: it reads the fields the caller has written so far,
//! and the caller reads what the method writes (REQ-LOW-lowering-221,
//! REQ-LOW-codegen-222).

use crate::common::assert_run_with;
use ironplc_parser::options::CompilerOptions;

fn opts_with_fb_inheritance() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_this_pointer: true,
        ..CompilerOptions::default()
    }
}

#[test]
fn end_to_end_when_body_calls_own_methods_through_this_then_fields_change() {
    let source = "
FUNCTION_BLOCK FB_M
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
    r := r + a - b;
END_METHOD
    r := 10.0;
    THIS^.Check(1.0, THIS^.Sq(2.0));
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
    assert_run_with(source, &opts_with_fb_inheritance(), &[("result", 7.0f64)]);
}

#[test]
fn end_to_end_when_method_calls_sibling_through_this_then_both_see_live_fields() {
    let source = "
FUNCTION_BLOCK FB_Counter
VAR
    n : DINT;
END_VAR
METHOD Inc : DINT
    n := n + 1;
    Inc := n;
END_METHOD
METHOD Bump : DINT
VAR
    first : DINT;
END_VAR
    n := n + 100;
    first := THIS^.Inc();
    Bump := first * 1000 + THIS^.Inc();
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    c : FB_Counter;
    r : DINT;
    n : DINT;
END_VAR
    c.Inc();
    r := c.Bump();
    n := c.Inc();
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("r", 102_103i64), ("n", 104i64)],
    );
}

#[test]
fn end_to_end_when_derived_body_calls_inherited_method_through_this_then_fields_cross() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR_OUTPUT
    own : INT;
    seen : INT;
END_VAR
    own := own + 5;
    n := n + 10;
    THIS^.Inc();
    seen := n + own;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived;
    r : INT;
    o : INT;
END_VAR
    d();
    d();
    r := d.seen;
    o := d.own;
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("r", 32i64), ("o", 10i64)],
    );
}

#[test]
fn end_to_end_when_derived_method_calls_inherited_method_through_this_then_fields_cross() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Twice : INT
VAR_INPUT
    k : INT;
END_VAR
    n := n * 2 + k;
    Twice := n;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR
    calls : INT;
END_VAR
METHOD Run : INT
    calls := calls + 1;
    n := n + 3;
    Run := THIS^.Twice(k := calls) + calls * 100;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived;
    r1 : INT;
    r2 : INT;
END_VAR
    r1 := d.Run();
    r2 := d.Run();
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("r1", 107i64), ("r2", 222i64)],
    );
}

#[test]
fn end_to_end_when_override_calls_base_method_through_super_then_both_run() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Advance
    n := n + 1;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR
    m : INT := 1;
END_VAR
METHOD Advance
    SUPER^.Advance();
    n := n * 10;
    m := m + n;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived;
    b : FB_Base;
    rn : INT;
    rb : INT;
END_VAR
    d.Advance();
    d.Advance();
    b.Advance();
    rn := d.n;
    rb := b.n;
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("rn", 110i64), ("rb", 1i64)],
    );
}

#[test]
fn end_to_end_when_inherited_method_calls_sibling_through_this_on_derived_instance_then_runs() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
METHOD IncTwice : INT
    THIS^.Inc();
    THIS^.Inc();
    IncTwice := n;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR
    extra : INT := 9;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived;
    r : INT;
END_VAR
    d.IncTwice();
    r := d.IncTwice();
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 4i64)]);
}

#[test]
fn end_to_end_when_method_output_read_through_this_then_caller_has_it() {
    let source = "
FUNCTION_BLOCK FB_Div
VAR_OUTPUT
    q : DINT;
    rem : DINT;
END_VAR
METHOD Split : DINT
VAR_INPUT
    a : DINT;
    k : DINT;
END_VAR
VAR_OUTPUT
    high : DINT;
END_VAR
    high := a / k;
    Split := a MOD k;
END_METHOD
    rem := THIS^.Split(a := 17, k := 5, high => q);
END_FUNCTION_BLOCK

PROGRAM main
VAR
    f : FB_Div;
    q : DINT;
    r : DINT;
END_VAR
    f();
    q := f.q;
    r := f.rem;
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("q", 3i64), ("r", 2i64)],
    );
}

#[test]
fn end_to_end_when_derived_body_calls_inherited_method_with_string_input_then_runs() {
    let source = "
FUNCTION_BLOCK FB_Suite
VAR
    failures : INT;
    lastLength : INT;
END_VAR
METHOD AssertEquals
VAR_INPUT
    expected : DINT;
    actual : DINT;
    message : STRING;
END_VAR
    IF expected <> actual THEN
        failures := failures + 1;
        lastLength := LEN(message);
    END_IF;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Test EXTENDS FB_Suite
VAR_OUTPUT
    seenFailures : INT;
    seenLength : INT;
END_VAR
    THIS^.AssertEquals(expected := 1, actual := 1, message := 'ok');
    THIS^.AssertEquals(expected := 1, actual := 2, message := 'mismatch');
    seenFailures := failures;
    seenLength := lastLength;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    t : FB_Test;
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
        &[("f", 1i64), ("l", 8i64)],
    );
}

#[test]
fn end_to_end_when_inherited_method_calls_inherited_sibling_from_three_levels_down_then_runs() {
    let source = "
FUNCTION_BLOCK FB_Root
VAR
    total : DINT;
END_VAR
METHOD Add
VAR_INPUT
    amount : DINT;
END_VAR
    total := total + amount;
END_METHOD
METHOD AddTwice : DINT
VAR_INPUT
    amount : DINT;
END_VAR
    THIS^.Add(amount);
    THIS^.Add(amount := amount);
    AddTwice := total;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Middle EXTENDS FB_Root
VAR
    middle : DINT := 1000;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Leaf EXTENDS FB_Middle
VAR_OUTPUT
    seen : DINT;
END_VAR
    seen := THIS^.AddTwice(3) + middle;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    leaf : FB_Leaf;
    r : DINT;
END_VAR
    leaf();
    leaf();
    r := leaf.seen;
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 1012i64)]);
}

#[test]
fn end_to_end_when_derived_body_reads_output_of_inherited_method_through_this_then_has_it() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    n : DINT := 17;
END_VAR
METHOD Split : DINT
VAR_INPUT
    k : DINT;
END_VAR
VAR_OUTPUT
    high : DINT;
END_VAR
    high := n / k;
    Split := n MOD k;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR_OUTPUT
    q : DINT;
    rem : DINT;
END_VAR
    rem := THIS^.Split(k := 5, high => q);
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived;
    q : DINT;
    r : DINT;
END_VAR
    d();
    q := d.q;
    r := d.rem;
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("q", 3i64), ("r", 2i64)],
    );
}

#[test]
fn compile_when_inherited_method_with_array_local_called_through_this_then_not_implemented() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Fill
VAR
    values : ARRAY[1..3] OF INT;
END_VAR
    values[1] := 1;
    n := values[1];
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
    THIS^.Fill();
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived;
END_VAR
    d();
END_PROGRAM
";
    let result = crate::common::try_parse_and_compile(source, &opts_with_fb_inheritance());

    assert_eq!(result.unwrap_err().code, "P9999");
}
