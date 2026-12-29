//! Tests for writes to a `VAR_IN_OUT CONSTANT` parameter
//! (`--allow-in-out-constant`): the POU that declares it may read it, and
//! call it when it is a function block instance, but writes it as it may
//! not write any other constant (P4064) and may not take its address
//! (P4119). An argument bound to a `VAR_IN_OUT CONSTANT` parameter is not
//! written by the call.

use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

fn opts() -> CompilerOptions {
    CompilerOptions {
        allow_in_out_constant: true,
        allow_fb_inheritance: true,
        allow_pointer_to: true,
        allow_adr: true,
        ..CompilerOptions::default()
    }
}

/// A function block whose instance a `VAR_IN_OUT CONSTANT` parameter holds.
const COUNTER: &str = "
FUNCTION_BLOCK Counter
VAR_INPUT
    step : INT;
END_VAR
VAR_OUTPUT
    count : INT;
END_VAR
    count := count + step;
END_FUNCTION_BLOCK
";

/// `COUNTER` and a function whose body is `body`, with the parameters
/// `c : Counter` and `z : INT` declared `VAR_IN_OUT CONSTANT`.
fn with_counter(body: &str) -> String {
    format!(
        "{COUNTER}
FUNCTION F : INT
VAR_IN_OUT CONSTANT
    c : Counter;
    z : INT;
END_VAR
VAR
    p : POINTER TO INT;
END_VAR
{body}
END_FUNCTION"
    )
}

rule_ok!(
    apply_when_in_out_constant_is_read_then_ok,
    &with_counter("F := z + c.count;"),
    opts()
);

rule_ok!(
    apply_when_in_out_constant_instance_called_without_inputs_then_ok,
    &with_counter("c();\nF := c.count;"),
    opts()
);

rule_err!(
    apply_when_in_out_constant_assigned_then_error,
    &with_counter("z := 1;\nF := z;"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_err!(
    apply_when_in_out_constant_instance_called_with_inputs_then_error,
    &with_counter("c(step := 1);\nF := c.count;"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_err!(
    apply_when_in_out_constant_instance_member_assigned_then_error,
    &with_counter("c.step := 1;\nF := c.count;"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_err!(
    apply_when_in_out_constant_is_output_binding_target_then_error,
    &with_counter("c(count => z);\nF := z;"),
    [Problem::ConstantVariableWritten],
    opts()
);

rule_err!(
    apply_when_address_of_in_out_constant_taken_then_error,
    &with_counter("p := ADR(z);\nF := z;"),
    [Problem::ConstantAddressTaken],
    opts()
);

rule_err!(
    apply_when_in_out_constant_passed_to_in_out_then_error,
    "
FUNCTION G : INT
VAR_IN_OUT
    y : INT;
END_VAR
    G := y;
END_FUNCTION
FUNCTION F : INT
VAR_IN_OUT CONSTANT
    z : INT;
END_VAR
    F := G(y := z);
END_FUNCTION",
    [Problem::ConstantVariableWritten],
    opts()
);

rule_ok!(
    apply_when_in_out_constant_passed_to_in_out_constant_then_ok,
    "
FUNCTION G : INT
VAR_IN_OUT CONSTANT
    y : INT;
END_VAR
    G := y;
END_FUNCTION
FUNCTION F : INT
VAR_IN_OUT CONSTANT
    z : INT;
END_VAR
    F := G(y := z);
END_FUNCTION",
    opts()
);

// The parameter of a function block or a method takes its argument as a
// function's does: a `VAR_IN_OUT CONSTANT` one does not write it.
rule_ok!(
    apply_when_in_out_constant_bound_to_in_out_constant_of_block_and_method_then_ok,
    "
FUNCTION_BLOCK Show
VAR_IN_OUT CONSTANT
    v : INT;
END_VAR
VAR_OUTPUT
    q : INT;
END_VAR
    q := v;
END_FUNCTION_BLOCK
FUNCTION_BLOCK Owner
VAR_IN_OUT CONSTANT
    z : INT;
END_VAR
VAR
    s : Show;
END_VAR
METHOD M : INT
VAR_IN_OUT CONSTANT
    w : INT;
END_VAR
    M := w;
END_METHOD
    s(v := z);
    M(w := z);
END_FUNCTION_BLOCK",
    opts()
);
