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
