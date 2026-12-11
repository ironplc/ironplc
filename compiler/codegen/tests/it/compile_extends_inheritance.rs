//! A derived function block's instance holds the fields it inherits
//! through `EXTENDS`, laid out before its own, so its body reads and writes
//! them and a call binds them as it does the block's own (issue 1438).

use crate::common::{assert_run_with, try_parse_and_compile};
use ironplc_parser::options::CompilerOptions;

fn opts_with_fb_inheritance() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    }
}

#[test]
fn end_to_end_when_derived_body_writes_inherited_local_then_instance_keeps_it() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    count : INT;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR_OUTPUT
    seen : INT;
END_VAR
    count := count + 1;
    seen := count;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived;
    r : INT;
END_VAR
    d();
    d();
    r := d.seen;
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 2i64)]);
}

#[test]
fn end_to_end_when_call_binds_inherited_input_and_reads_inherited_output_then_derived_body_sees_them(
) {
    let source = "
FUNCTION_BLOCK FB_Base
VAR_INPUT
    a : DINT;
END_VAR
VAR_OUTPUT
    q : DINT;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR_INPUT
    b : DINT;
END_VAR
    q := a * 10 + b;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived;
    r : DINT;
END_VAR
    d(b := 2, a := 4);
    r := d.q;
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 42i64)]);
}

#[test]
fn end_to_end_when_inherited_field_has_initial_value_then_derived_instance_starts_with_it() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    k : DINT := 7;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR_OUTPUT
    q : DINT;
END_VAR
    q := k;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived;
    r : DINT;
END_VAR
    d();
    r := d.q;
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 7i64)]);
}

#[test]
fn end_to_end_when_chain_of_three_then_leaf_reaches_every_ancestor_field() {
    let source = "
FUNCTION_BLOCK FB_Root
VAR
    x : DINT := 1;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Middle EXTENDS FB_Root
VAR
    y : DINT := 20;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Leaf EXTENDS FB_Middle
VAR_OUTPUT
    q : DINT;
END_VAR
    q := x + y + 300;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    l : FB_Leaf;
    r : DINT;
END_VAR
    l();
    r := l.q;
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 321i64)]);
}

#[test]
fn end_to_end_when_base_and_derived_instances_run_then_each_keeps_its_own_fields() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR_INPUT
    delta : DINT;
END_VAR
VAR_OUTPUT
    total : DINT;
END_VAR
    total := total + delta;
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR_OUTPUT
    twice : DINT;
END_VAR
    total := total + delta;
    twice := total * 2;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    b : FB_Base;
    d : FB_Derived;
    rb : DINT;
    rd : DINT;
    rt : DINT;
END_VAR
    b(delta := 1);
    d(delta := 5);
    d(delta := 5);
    rb := b.total;
    rd := d.total;
    rt := d.twice;
END_PROGRAM
";
    assert_run_with(
        source,
        &opts_with_fb_inheritance(),
        &[("rb", 1i64), ("rd", 10i64), ("rt", 20i64)],
    );
}

#[test]
fn compile_when_call_to_inherited_method_of_block_with_fields_then_not_implemented() {
    let source = "
FUNCTION_BLOCK FB_Motor
VAR
    running : BOOL;
END_VAR
METHOD Start
    running := TRUE;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_AdvancedMotor EXTENDS FB_Motor
VAR
    speed : INT;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_AdvancedMotor;
END_VAR
    m.Start();
END_PROGRAM
";

    let result = try_parse_and_compile(source, &opts_with_fb_inheritance());

    assert!(result.is_err());
    assert_eq!(result.unwrap_err().code, "P9999");
}

#[test]
fn end_to_end_when_instance_initializer_names_inherited_field_then_derived_instance_starts_with_it()
{
    let source = "
FUNCTION_BLOCK FB_Base
VAR_INPUT
    k : DINT := 7;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR_OUTPUT
    q : DINT;
END_VAR
    q := k;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Derived := (k := 3);
    r : DINT;
END_VAR
    d();
    r := d.q;
END_PROGRAM
";
    assert_run_with(source, &opts_with_fb_inheritance(), &[("r", 3i64)]);
}

#[test]
fn end_to_end_when_base_refers_to_derived_type_then_both_instances_run() {
    let source = "
FUNCTION_BLOCK FB_Base
VAR
    other : REF_TO FB_Derived;
    count : DINT;
END_VAR
VAR_OUTPUT
    seen : DINT;
END_VAR
    count := count + 1;
    seen := count;
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR_OUTPUT
    twice : DINT;
END_VAR
    count := count + 2;
    twice := count * 2;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    b : FB_Base;
    d : FB_Derived;
    rb : DINT;
    rd : DINT;
END_VAR
    b();
    d();
    rb := b.seen;
    rd := d.twice;
END_PROGRAM
";
    let options = CompilerOptions {
        allow_ref_to: true,
        ..opts_with_fb_inheritance()
    };
    assert_run_with(source, &options, &[("rb", 1i64), ("rd", 4i64)]);
}
