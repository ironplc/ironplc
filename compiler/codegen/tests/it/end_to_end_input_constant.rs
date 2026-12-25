//! A `VAR_INPUT CONSTANT` input (`--allow-input-constant`) takes its value
//! from the caller, and its initial value is only the default. It binds by
//! name and by position in declaration order with the other inputs.

use ironplc_parser::options::CompilerOptions;

use crate::common::assert_run_with;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_input_constant: true,
        allow_omitted_call_argument: true,
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    }
}

/// `Digits`, a function whose `VAR_INPUT CONSTANT` block is between two
/// `VAR_INPUT` blocks, and a program that assigns `call` to `r`. The result
/// shows which digit each input took.
fn function_program(call: &str) -> String {
    format!(
        "
FUNCTION Digits : DINT
VAR_INPUT
    a : DINT;
END_VAR
VAR_INPUT CONSTANT
    k : DINT := 7;
    low : DINT;
END_VAR
VAR_INPUT
    b : DINT;
END_VAR
    Digits := a * 1000 + k * 100 + low * 10 + b;
END_FUNCTION
PROGRAM main
VAR
    r : DINT;
END_VAR
    r := {call};
END_PROGRAM"
    )
}

#[test]
fn end_to_end_when_function_input_constant_named_then_caller_value() {
    assert_run_with::<i32>(
        &function_program("Digits(b := 4, low := 3, k := 2, a := 1)"),
        &options(),
        &[("r", 1234)],
    );
}

#[test]
fn end_to_end_when_function_input_constant_positional_then_declaration_order() {
    assert_run_with::<i32>(
        &function_program("Digits(1, 2, 3, 4)"),
        &options(),
        &[("r", 1234)],
    );
}

#[test]
fn end_to_end_when_function_input_constant_omitted_then_initial_value_or_zero() {
    assert_run_with::<i32>(
        &function_program("Digits(a := 1, b := 4)"),
        &options(),
        &[("r", 1704)],
    );
}

/// A function block with a `VAR_INPUT` and a `VAR_INPUT CONSTANT` block, and
/// a program with two instances of it whose body is `body`.
fn block_program(body: &str) -> String {
    format!(
        "
FUNCTION_BLOCK Control
VAR_INPUT
    x : DINT;
END_VAR
VAR_INPUT CONSTANT
    k : DINT := 2;
    low : DINT;
END_VAR
VAR_OUTPUT
    y : DINT;
END_VAR
    y := x * k + low;
END_FUNCTION_BLOCK
PROGRAM main
VAR
    first : Control;
    second : Control;
    r : DINT;
    s : DINT;
END_VAR
{body}
END_PROGRAM"
    )
}

#[test]
fn end_to_end_when_block_input_constant_named_then_each_instance_has_its_value() {
    assert_run_with::<i32>(
        &block_program(
            "first(x := 10, k := 3, low := 1);
         second(x := 10, low := 5);
         r := first.y;
         s := second.y;",
        ),
        &options(),
        &[("r", 31), ("s", 25)],
    );
}

#[test]
fn end_to_end_when_block_input_constant_positional_then_declaration_order() {
    assert_run_with::<i32>(
        &block_program("first(10, 4, 1); r := first.y;"),
        &options(),
        &[("r", 41)],
    );
}

#[test]
fn end_to_end_when_block_input_constant_omitted_later_then_keeps_value_of_previous_call() {
    assert_run_with::<i32>(
        &block_program(
            "first(x := 10, k := 3, low := 1);
         r := first.y;
         first(x := 20);
         s := first.y;",
        ),
        &options(),
        &[("r", 31), ("s", 61)],
    );
}

e2e_i32_with!(
    end_to_end_when_instance_initializer_sets_input_constant_then_only_that_instance_has_it,
    options(),
    "
FUNCTION_BLOCK Gain
VAR_INPUT CONSTANT
    k : DINT := 2;
END_VAR
VAR_OUTPUT
    q : DINT;
END_VAR
    q := k * 10;
END_FUNCTION_BLOCK
PROGRAM main
VAR
    set : Gain := (k := 5);
    plain : Gain;
    r : DINT;
    s : DINT;
END_VAR
    set();
    plain();
    r := set.q;
    s := plain.q;
END_PROGRAM",
    &[("r", 50), ("s", 20)],
);

// The input is a variable to the caller, which may read it.
#[test]
fn end_to_end_when_block_input_constant_read_from_outside_then_caller_value() {
    assert_run_with::<i32>(
        &block_program("first(x := 1, k := 9); r := first.k; s := second.k;"),
        &options(),
        &[("r", 9), ("s", 2)],
    );
}

e2e_i32_with!(
    end_to_end_when_method_input_constant_then_caller_value,
    options(),
    "
FUNCTION_BLOCK Owner
METHOD Twice : DINT
VAR_INPUT CONSTANT
    v : DINT := 5;
END_VAR
    Twice := v * 2;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    o : Owner;
    r : DINT;
    s : DINT;
END_VAR
    r := o.Twice(v := 21);
    s := o.Twice(4);
END_PROGRAM",
    &[("r", 42), ("s", 8)],
);

// Nothing calls a program with an argument here, so it reads its default.
e2e_i32_with!(
    end_to_end_when_program_input_constant_then_initial_value,
    options(),
    "
PROGRAM main
VAR_INPUT CONSTANT
    k : DINT := 6;
END_VAR
VAR
    r : DINT;
END_VAR
    r := k * 7;
END_PROGRAM",
    &[("r", 42)],
);

// `LEN` of a constant string is folded; the caller's value must not be.
e2e_i32_with!(
    end_to_end_when_string_input_constant_measured_then_length_of_caller_value,
    options(),
    "
FUNCTION Measure : INT
VAR_INPUT CONSTANT
    s : STRING := 'default';
END_VAR
    Measure := LEN(s);
END_FUNCTION
PROGRAM main
VAR
    r : INT;
    t : INT;
END_VAR
    r := Measure(s := 'abc');
    t := Measure();
END_PROGRAM",
    &[("r", 3), ("t", 7)],
);
