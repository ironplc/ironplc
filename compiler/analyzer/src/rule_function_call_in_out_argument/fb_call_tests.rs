//! Tests for the argument a function block invocation passes to a
//! `VAR_IN_OUT` of the instance: a variable (P4058) of the parameter's type
//! exactly (P4059) that the caller can prove writable (P4060), as for a
//! function's `VAR_IN_OUT`.

use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

fn opts() -> CompilerOptions {
    CompilerOptions::default()
}

/// A function block `ACC` with a `VAR_IN_OUT` `n : INT`, then a program
/// whose declarations are `decls` and whose body is `body`.
fn calling(decls: &str, body: &str) -> String {
    format!(
        "
FUNCTION_BLOCK ACC
VAR_IN_OUT
    n : INT;
END_VAR
VAR_INPUT
    d : INT;
END_VAR
    n := n + d;
END_FUNCTION_BLOCK
PROGRAM main
VAR a : ACC; END_VAR
{decls}
{body}
END_PROGRAM"
    )
}

rule_ok!(
    apply_when_fb_in_out_argument_is_variable_then_ok,
    &calling("VAR x : INT; END_VAR", "a(n := x, d := 1);"),
    opts()
);

rule_ok!(
    apply_when_fb_in_out_argument_is_array_element_then_ok,
    &calling("VAR arr : ARRAY[1..2] OF INT; END_VAR", "a(n := arr[1]);"),
    opts()
);

rule_err!(
    apply_when_fb_in_out_argument_is_literal_then_p4058,
    &calling("", "a(n := 5);"),
    [Problem::FunctionCallInOutArgNotVariable],
    opts()
);

rule_err!(
    apply_when_fb_in_out_argument_is_expression_then_p4058,
    &calling("VAR x : INT; END_VAR", "a(n := x + 1);"),
    [Problem::FunctionCallInOutArgNotVariable],
    opts()
);

// An implicit widening that a VAR_INPUT accepts is refused: the block would
// store INT values in the caller's DINT, or DINT values in an INT.
rule_err!(
    apply_when_fb_in_out_argument_type_differs_then_p4059,
    &calling("VAR x : DINT; END_VAR", "a(n := x);"),
    [Problem::FunctionCallInOutArgTypeMismatch],
    opts()
);

rule_err!(
    apply_when_fb_in_out_argument_is_constant_then_p4060,
    &calling("VAR CONSTANT k : INT := 3; END_VAR", "a(n := k);"),
    [Problem::InOutArgNotWritable],
    opts()
);

rule_err!(
    apply_when_fb_in_out_argument_is_output_of_instance_then_p4060,
    &format!(
        "
FUNCTION_BLOCK SRC
VAR_OUTPUT q : INT; END_VAR
END_FUNCTION_BLOCK
{}",
        calling("VAR s : SRC; END_VAR", "a(n := s.q);")
    ),
    [Problem::InOutArgNotWritable],
    opts()
);
