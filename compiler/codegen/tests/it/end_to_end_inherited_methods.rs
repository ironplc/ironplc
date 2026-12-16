//! A method a function block inherits through `EXTENDS` from a block that
//! declares fields runs on the derived instance: it reads and writes the
//! fields the derived instance inherits, and leaves the derived block's own
//! fields as they were (REQ-LOW-codegen-178).

use crate::common::assert_run_with;
use ironplc_parser::options::CompilerOptions;

fn opts_with_fb_inheritance() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    }
}

#[test]
fn end_to_end_when_inherited_method_writes_base_field_then_derived_body_sees_it() {
    let source = "
FUNCTION_BLOCK FB_Motor
VAR
    running : BOOL;
    starts : INT;
END_VAR
METHOD Start
    running := TRUE;
    starts := starts + 1;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_AdvancedMotor EXTENDS FB_Motor
VAR_OUTPUT
    seen : INT;
    speed : INT;
END_VAR
    IF running THEN
        seen := starts;
    END_IF;
    speed := speed + 5;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_AdvancedMotor;
    rs : INT;
    rv : INT;
END_VAR
    m();
    m.Start();
    m.Start();
    m();
    rs := m.seen;
    rv := m.speed;
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("rs", 2i64), ("rv", 10i64)],
    );
}

#[test]
fn end_to_end_when_inherited_method_returns_base_field_then_expression_has_value() {
    let source = "
FUNCTION_BLOCK FB_Counter
VAR_INPUT
    stride : INT := 3;
END_VAR
VAR
    count : INT;
END_VAR
METHOD Next : INT
    count := count + stride;
    Next := count;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Named EXTENDS FB_Counter
VAR
    tag : INT := 7;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR
    c : FB_Named;
    r : INT;
END_VAR
    r := c.Next() + c.Next();
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 9i64)]);
}

#[test]
fn end_to_end_when_method_inherited_through_chain_of_three_then_leaf_keeps_root_field() {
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
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Middle EXTENDS FB_Root
VAR
    middle : DINT := 100;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Leaf EXTENDS FB_Middle
VAR_OUTPUT
    seen : DINT;
    own : DINT;
END_VAR
    seen := total + middle;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    leaf : FB_Leaf;
    r : DINT;
END_VAR
    leaf.Add(4);
    leaf.Add(amount := 5);
    leaf();
    r := leaf.seen;
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 109i64)]);
}

#[test]
fn end_to_end_when_inherited_method_called_on_base_and_derived_then_each_keeps_its_own_fields() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc : INT
    n := n + 1;
    Inc := n;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR
    extra : INT;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR
    b : FB_Base;
    d : FB_Derived;
    rb : INT;
    rd : INT;
END_VAR
    b.Inc();
    d.Inc();
    d.Inc();
    rb := b.Inc();
    rd := d.Inc();
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("rb", 2i64), ("rd", 3i64)],
    );
}

#[test]
fn end_to_end_when_derived_blocks_call_inherited_methods_through_helpers_then_each_runs_its_copy() {
    // Each suite calls methods it inherits, of two and of four inputs,
    // through a private helper of its own. Each block takes a copy of each,
    // laid out after every block's own methods (REQ-LOW-codegen-222), and
    // each call runs the copy it names (REQ-CF-codegen-036).
    let source = "
FUNCTION_BLOCK FB_Suite
VAR_OUTPUT
    failed : INT;
    asserts : INT;
END_VAR
METHOD PUBLIC AssertTrue
VAR_INPUT
    Condition : BOOL;
    Message : STRING;
END_VAR
    asserts := asserts + 1;
    IF NOT Condition THEN
        failed := failed + 1;
    END_IF;
END_METHOD
METHOD PUBLIC AssertNear
VAR_INPUT
    Expected : LREAL;
    Actual : LREAL;
    Delta : LREAL;
    Message : STRING;
END_VAR
    asserts := asserts + 1;
    IF ABS(Expected - Actual) > Delta THEN
        failed := failed + 1;
    END_IF;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_A_Tests EXTENDS FB_Suite
METHOD PRIVATE CheckNear
VAR_INPUT
    e : LREAL;
    a : LREAL;
END_VAR
    AssertNear(Expected := e, Actual := a, Delta := 0.5, Message := 'A');
END_METHOD
    CheckNear(1.0, 1.25);
    CheckNear(1.0, 3.0);
    AssertTrue(Condition := TRUE, Message := 'A');
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_B_Tests EXTENDS FB_Suite
METHOD PRIVATE Positive
    AssertTrue(Condition := FALSE, Message := 'B');
END_METHOD
METHOD PRIVATE CheckNear
VAR_INPUT
    e : LREAL;
    a : LREAL;
    d : LREAL;
END_VAR
    AssertNear(Expected := e, Actual := a, Delta := d, Message := 'B');
END_METHOD
    Positive();
    CheckNear(2.0, 2.0, 0.1);
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_C_Tests EXTENDS FB_Suite
METHOD PRIVATE CheckNear
VAR_INPUT
    e : LREAL;
    a : LREAL;
END_VAR
    AssertNear(Expected := e, Actual := a, Delta := 0.1, Message := 'C');
END_METHOD
    CheckNear(5.0, 6.0);
END_FUNCTION_BLOCK

PROGRAM main
VAR
    a : FB_A_Tests;
    b : FB_B_Tests;
    c : FB_C_Tests;
    af : INT;
    aa : INT;
    bf : INT;
    ba : INT;
    cf : INT;
    ca : INT;
END_VAR
    a();
    b();
    c();
    af := a.failed;
    aa := a.asserts;
    bf := b.failed;
    ba := b.asserts;
    cf := c.failed;
    ca := c.asserts;
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[
            ("af", 1i64),
            ("aa", 3i64),
            ("bf", 1i64),
            ("ba", 2i64),
            ("cf", 1i64),
            ("ca", 1i64),
        ],
    );
}

#[test]
fn end_to_end_when_block_with_copy_precedes_block_with_same_shaped_method_then_each_call_runs_its_own(
) {
    // `S1`'s copy of `Check` and `T`'s own `Bump` take the same inputs, so a
    // call that ran the other's body would pass the verifier and compute the
    // other's result. Each call runs the body it names (REQ-CF-codegen-036).
    let source = "
FUNCTION_BLOCK BASE
VAR_OUTPUT
    n : INT;
END_VAR
METHOD PUBLIC Check
VAR_INPUT
    e : LREAL;
    a : LREAL;
END_VAR
    IF e <> a THEN
        n := n + 1;
    END_IF;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK T EXTENDS BASE
VAR_OUTPUT
    m : INT;
END_VAR
METHOD PUBLIC Bump
VAR_INPUT
    x : LREAL;
    y : LREAL;
END_VAR
    IF x <> y THEN
        m := m + 10;
    END_IF;
END_METHOD
    Bump(1.0, 2.0);
END_FUNCTION_BLOCK

FUNCTION_BLOCK S1 EXTENDS BASE
    Check(e := 1.0, a := 2.0);
END_FUNCTION_BLOCK

PROGRAM main
VAR
    s1 : S1;
    t : T;
    n : INT;
    m : INT;
    tn : INT;
END_VAR
    s1();
    t();
    n := s1.n;
    m := t.m;
    tn := t.n;
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("n", 1i64), ("m", 10i64), ("tn", 0i64)],
    );
}
