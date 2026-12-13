//! End-to-end integration tests for the ATAN2 function, a standard function
//! with `allow_atan2` (IEC 61131-3 Edition 3).

use crate::common::assert_run_near_with;
use ironplc_parser::options::CompilerOptions;

fn atan2() -> CompilerOptions {
    CompilerOptions {
        allow_atan2: true,
        ..CompilerOptions::default()
    }
}

/// A program that assigns `ATAN2(y, x)` of `y` and `x` of type `ty`.
fn program(ty: &str, y: &str, x: &str) -> String {
    format!(
        "
PROGRAM main
  VAR
    y : {ty};
    x : {ty};
    result : {ty};
  END_VAR
  y := {y};
  x := {x};
  result := ATAN2(y, x);
END_PROGRAM
"
    )
}

#[test]
fn end_to_end_when_atan2_real_one_one_then_pi_quarter() {
    assert_run_near_with(
        &program("REAL", "1.0", "1.0"),
        &atan2(),
        1e-5,
        &[("result", std::f32::consts::FRAC_PI_4)],
    );
}

#[test]
fn end_to_end_when_atan2_real_zero_one_then_zero() {
    assert_run_near_with(
        &program("REAL", "0.0", "1.0"),
        &atan2(),
        1e-5,
        &[("result", 0.0_f32)],
    );
}

#[test]
fn end_to_end_when_atan2_real_one_zero_then_pi_half() {
    assert_run_near_with(
        &program("REAL", "1.0", "0.0"),
        &atan2(),
        1e-5,
        &[("result", std::f32::consts::FRAC_PI_2)],
    );
}

#[test]
fn end_to_end_when_atan2_lreal_neg_one_neg_one_then_neg_three_pi_quarter() {
    assert_run_near_with(
        &program("LREAL", "-1.0", "-1.0"),
        &atan2(),
        1e-12,
        &[("result", -3.0 * std::f64::consts::FRAC_PI_4)],
    );
}
