//! Tests for writes to a `VAR_INPUT CONSTANT` input
//! (`--allow-input-constant`): the POU that declares it may read it, but
//! writes it as it may not write any other constant (P4064) and may not take
//! its address (P4119). The caller gives the input its value in a call or in
//! the instance's initializer, and may not assign it through the instance.

use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

fn opts() -> CompilerOptions {
    CompilerOptions {
        allow_input_constant: true,
        allow_fb_inheritance: true,
        allow_this_pointer: true,
        allow_pointer_to: true,
        allow_adr: true,
        ..CompilerOptions::default()
    }
}

/// A function block with a `VAR_INPUT CONSTANT` input `k`, whose method's
/// body is `method` and whose own body is `body`.
fn block(method: &str, body: &str) -> String {
    format!(
        "
FUNCTION Bump : INT
VAR_IN_OUT
    v : INT;
END_VAR
    Bump := v;
END_FUNCTION
FUNCTION_BLOCK Gain
VAR_INPUT CONSTANT
    k : INT := 2;
END_VAR
VAR_OUTPUT
    q : INT;
END_VAR
VAR
    p : POINTER TO INT;
END_VAR
METHOD M
{method}
END_METHOD
{body}
END_FUNCTION_BLOCK"
    )
}

/// `block` and a program with an instance `g` of it whose body is `body`.
fn caller(body: &str) -> String {
    format!(
        "{}
PROGRAM main
VAR
    g : Gain;
    x : INT;
END_VAR
{body}
END_PROGRAM",
        block("q := k;", "q := k;")
    )
}

rule_ok!(
    apply_when_input_constant_is_read_then_ok,
    &block("q := k;", "q := k + 1;"),
    opts()
);

rule_err!(
    apply_when_input_constant_assigned_in_body_then_error,
    &block("q := k;", "k := 3;"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_err!(
    apply_when_input_constant_assigned_in_method_then_error,
    &block("k := 3;", "q := k;"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_err!(
    apply_when_input_constant_assigned_through_this_then_error,
    &block("THIS^.k := 3;", "q := k;"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_err!(
    apply_when_input_constant_is_for_control_then_error,
    &block("q := k;", "FOR k := 1 TO 3 DO q := k; END_FOR;"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_err!(
    apply_when_input_constant_passed_to_in_out_then_error,
    &block("q := k;", "q := Bump(v := k);"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_err!(
    apply_when_address_of_input_constant_taken_then_error,
    &block("q := k;", "p := ADR(k);"),
    [Problem::ConstantAddressTaken],
    opts()
);

rule_err!(
    apply_when_function_input_constant_assigned_then_error,
    "
FUNCTION F : INT
VAR_INPUT CONSTANT
    k : INT;
END_VAR
    k := 1;
    F := k;
END_FUNCTION",
    [Problem::ConstantVariableWritten],
    opts()
);

// Outside the block, an input that is CONSTANT is read-only through the
// instance.
rule_err!(
    apply_when_input_constant_assigned_through_instance_then_error,
    &caller("g.k := 3; g(); x := g.q;"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_ok!(
    apply_when_instance_initializer_sets_input_constant_then_ok,
    &format!(
        "{}
FUNCTION_BLOCK Fine EXTENDS Gain
END_FUNCTION_BLOCK
PROGRAM main
VAR
    g : Gain := (k := 3);
    f : Fine := (k := 4);
END_VAR
g();
f();
END_PROGRAM",
        block("q := k;", "q := k;")
    ),
    opts()
);

rule_ok!(
    apply_when_call_gives_input_constant_a_value_then_ok,
    &caller("g(k := 3); x := g.k + g.q;"),
    opts()
);
