//! End-to-end tests that a value passed for a `VAR_INPUT` of a function or
//! method whose type is narrower than its operation type is narrowed to the
//! input's type, as a store to a variable of that type is. An argument used
//! to be passed at its operation type, so an `INT` input passed 32768 held
//! 32768.

use ironplc_parser::options::{CompilerOptions, Dialect};

e2e_i32!(
    end_to_end_when_function_int_input_does_not_fit_then_wrapped,
    "FUNCTION F : DINT
     VAR_INPUT x : INT; END_VAR
       F := x;
     END_FUNCTION
     PROGRAM main
     VAR i : INT := 32767; wrapped : DINT; fits : DINT; END_VAR
       wrapped := F(i + 1);
       fits := F(i);
     END_PROGRAM",
    &[("wrapped", -32768), ("fits", 32767)],
);

e2e_i32!(
    end_to_end_when_function_usint_input_does_not_fit_then_wrapped,
    "FUNCTION F : DINT
     VAR_INPUT x : USINT; END_VAR
       F := x / 2;
     END_FUNCTION
     PROGRAM main
     VAR u : USINT := 255; wrapped : DINT; END_VAR
       wrapped := F(u + 1);
     END_PROGRAM",
    &[("wrapped", 0)],
);

e2e_i32!(
    end_to_end_when_function_input_does_not_fit_then_copy_in_body_wrapped,
    "FUNCTION F : DINT
     VAR_INPUT x : INT; END_VAR
     VAR y : INT; END_VAR
       y := x;
       F := y;
     END_FUNCTION
     PROGRAM main
     VAR i : INT := 32767; wrapped : DINT; END_VAR
       wrapped := F(x := i + 1);
     END_PROGRAM",
    &[("wrapped", -32768)],
);

e2e_i32_with!(
    end_to_end_when_method_int_input_does_not_fit_then_wrapped,
    CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
    "FUNCTION_BLOCK FB
     METHOD M : DINT
     VAR_INPUT x : INT; END_VAR
       M := x;
     END_METHOD
     END_FUNCTION_BLOCK
     PROGRAM main
     VAR fb1 : FB; i : INT := 32767; wrapped : DINT; END_VAR
       wrapped := fb1.M(i + 1);
     END_PROGRAM",
    &[("wrapped", -32768)],
);

e2e_i32_with!(
    end_to_end_when_method_usint_input_does_not_fit_then_wrapped,
    CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
    "FUNCTION_BLOCK FB
     VAR_OUTPUT y : DINT; END_VAR
     METHOD M
     VAR_INPUT x : USINT; END_VAR
       y := x;
     END_METHOD
     END_FUNCTION_BLOCK
     PROGRAM main
     VAR fb1 : FB; u : USINT := 200; wrapped : DINT; END_VAR
       fb1.M(x := u + u);
       wrapped := fb1.y;
     END_PROGRAM",
    &[("wrapped", 144)],
);
