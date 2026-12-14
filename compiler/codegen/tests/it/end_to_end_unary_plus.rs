//! End-to-end tests for the unary plus operator (`--allow-unary-plus`):
//! `+x` is `x`, in an expression, in front of a literal written with white
//! space after the sign, and in a `VAR` initializer.

use ironplc_parser::options::CompilerOptions;

fn unary_plus_options() -> CompilerOptions {
    CompilerOptions {
        allow_unary_plus: true,
        allow_constant_initializer_expressions: true,
        ..CompilerOptions::default()
    }
}

// The shape AstroBROT's FB_PRECESS writes: `( +    0.0000003337 * t`.
e2e_f64_with!(
    end_to_end_when_unary_plus_on_lreal_then_operand_unchanged,
    unary_plus_options(),
    "
FUNCTION F_C : LREAL
VAR_INPUT
    x : LREAL;
END_VAR
F_C := (+x) + ( +    0.5 * x);
END_FUNCTION

PROGRAM main
VAR
    x : LREAL := 4.0;
    y : LREAL;
    z : LREAL := + 2.5;
END_VAR
y := F_C(x);
END_PROGRAM
",
    &[("x", 4.0), ("y", 6.0), ("z", 2.5)],
);

e2e_i32_with!(
    end_to_end_when_unary_plus_on_dint_then_operand_unchanged,
    unary_plus_options(),
    "
PROGRAM main
VAR
    x : DINT := -7;
    y : DINT;
    z : DINT;
END_VAR
y := +x;
z := + (x * 2) - + 3;
END_PROGRAM
",
    &[("x", -7), ("y", -7), ("z", -17)],
);
