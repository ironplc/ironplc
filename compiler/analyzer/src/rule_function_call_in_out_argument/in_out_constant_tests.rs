//! Tests for the argument of a function's `VAR_IN_OUT CONSTANT` parameter
//! (`--allow-in-out-constant`): a variable the caller may read, written or
//! not, and not a constant (P4121) nor a property (P4121). It must still be
//! a variable (P4058).

use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

fn opts() -> CompilerOptions {
    CompilerOptions {
        allow_in_out_constant: true,
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    }
}

/// A function `F` with a `VAR_IN_OUT CONSTANT` parameter `x`, then a
/// function `Caller` whose declarations are `decls` and whose body is
/// `body`.
fn calling(decls: &str, body: &str) -> String {
    format!(
        "
FUNCTION F : INT
VAR_IN_OUT CONSTANT
    x : INT;
END_VAR
    F := x;
END_FUNCTION
FUNCTION Caller : INT
{decls}
{body}
END_FUNCTION"
    )
}

rule_ok!(
    apply_when_variable_passed_then_ok,
    &calling("VAR a : INT; END_VAR", "Caller := F(x := a);"),
    opts()
);

// A VAR_INPUT cannot be proved writable, but it can be read.
rule_ok!(
    apply_when_input_passed_then_ok,
    &calling("VAR_INPUT i : INT; END_VAR", "Caller := F(x := i);"),
    opts()
);

rule_ok!(
    apply_when_in_out_constant_passed_on_then_ok,
    &calling(
        "VAR_IN_OUT CONSTANT y : INT; END_VAR",
        "Caller := F(x := y);"
    ),
    opts()
);

rule_ok!(
    apply_when_array_element_passed_then_ok,
    &calling(
        "VAR a : ARRAY[1..2] OF INT; END_VAR",
        "Caller := F(x := a[1]);"
    ),
    opts()
);

rule_err!(
    apply_when_var_constant_passed_then_error,
    &calling("VAR CONSTANT k : INT := 3; END_VAR", "Caller := F(x := k);"),
    [Problem::InOutConstantArgNotPassable],
    opts()
);

rule_err!(
    apply_when_literal_passed_then_error,
    &calling("VAR a : INT; END_VAR", "Caller := F(x := 5);"),
    [Problem::FunctionCallInOutArgNotVariable],
    opts()
);

rule_err!(
    apply_when_global_constant_passed_then_error,
    "
CONFIGURATION config
VAR_GLOBAL CONSTANT
    k : INT := 3;
END_VAR
RESOURCE res ON PLC
    TASK t(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM inst WITH t : main;
END_RESOURCE
END_CONFIGURATION
FUNCTION F : INT
VAR_IN_OUT CONSTANT
    x : INT;
END_VAR
    F := x;
END_FUNCTION
PROGRAM main
VAR_EXTERNAL CONSTANT
    k : INT;
END_VAR
VAR
    r : INT;
END_VAR
    r := F(x := k);
END_PROGRAM",
    [Problem::InOutConstantArgNotPassable],
    opts()
);

rule_err!(
    apply_when_property_of_instance_passed_then_error,
    "
FUNCTION_BLOCK FB
VAR
    v : INT;
END_VAR
PROPERTY P : INT
GET
    P := v;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK
FUNCTION F : INT
VAR_IN_OUT CONSTANT
    x : INT;
END_VAR
    F := x;
END_FUNCTION
PROGRAM main
VAR
    inst : FB;
    r : INT;
END_VAR
    r := F(x := inst.P);
END_PROGRAM",
    [Problem::InOutConstantArgNotPassable],
    opts()
);

rule_ok!(
    apply_when_output_of_instance_passed_then_ok,
    "
FUNCTION_BLOCK FB
VAR_OUTPUT
    q : INT;
END_VAR
    q := 1;
END_FUNCTION_BLOCK
FUNCTION F : INT
VAR_IN_OUT CONSTANT
    x : INT;
END_VAR
    F := x;
END_FUNCTION
PROGRAM main
VAR
    inst : FB;
    r : INT;
END_VAR
    r := F(x := inst.q);
END_PROGRAM",
    opts()
);

// A variable named through its global variable list is passed like any
// other variable.
rule_ok!(
    apply_when_variable_qualified_by_global_list_passed_then_ok,
    &calling("VAR a : INT; END_VAR", "Caller := F(x := GVL.counter);"),
    opts()
);

rule_err!(
    apply_when_property_of_enclosing_block_passed_then_error,
    "
FUNCTION F : INT
VAR_IN_OUT CONSTANT
    x : INT;
END_VAR
    F := x;
END_FUNCTION
FUNCTION_BLOCK FB
VAR
    v : INT;
END_VAR
METHOD M : INT
    M := F(x := P);
END_METHOD
PROPERTY P : INT
GET
    P := v;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK",
    [Problem::InOutConstantArgNotPassable],
    opts()
);
