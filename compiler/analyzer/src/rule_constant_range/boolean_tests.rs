//! Tests for how an integer literal that stands for neither `BOOL` is
//! reported. Where it is reported is tested on whole programs, in
//! `stages::boolean_literal_tests`.

use ironplc_problems::Problem;

rule_err_at!(
    apply_when_bool_initial_value_not_zero_or_one_then_error_at_literal,
    "PROGRAM main VAR flag : BOOL := 25; END_VAR END_PROGRAM",
    Problem::BooleanConstantNotZeroOrOne,
    "25"
);
