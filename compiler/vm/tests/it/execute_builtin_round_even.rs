//! VM tests for the ROUND_EVEN_F32 and ROUND_EVEN_F64 builtins: rounding to
//! the nearest integer that keeps the real type, a value halfway between two
//! integers going to the even one. Codegen emits them before the
//! float-to-integer conversion of an explicit conversion such as
//! `REAL_TO_INT`, which IEC 61131-3 rounds this way.

use rstest::rstest;

/// Bytecode: load pool[0], BUILTIN ROUND_EVEN_F32, store var[0].
fn round_even_f32_bytecode() -> Vec<u8> {
    #[rustfmt::skip]
    let bytecode = vec![
        0x02, 0x00, 0x00,  // LOAD_CONST_F32 pool[0]
        0x94, 0xAC, 0x03,  // BUILTIN ROUND_EVEN_F32 (0x03AC)
        0x12, 0x00, 0x00,  // STORE_VAR_F32 var[0]
        0x8C,              // RET_VOID
    ];
    bytecode
}

/// Bytecode: load pool[0], BUILTIN ROUND_EVEN_F64, store var[0].
fn round_even_f64_bytecode() -> Vec<u8> {
    #[rustfmt::skip]
    let bytecode = vec![
        0x03, 0x00, 0x00,  // LOAD_CONST_F64 pool[0]
        0x94, 0xAD, 0x03,  // BUILTIN ROUND_EVEN_F64 (0x03AD)
        0x13, 0x00, 0x00,  // STORE_VAR_F64 var[0]
        0x8C,              // RET_VOID
    ];
    bytecode
}

/// The examples of IEC 61131-3:2003 Table 22 footnote b, and the ties
/// either side of zero.
#[rstest]
#[case::above_half(1.6, 2.0)]
#[case::below_half(1.4, 1.0)]
#[case::negative_above_half(-1.6, -2.0)]
#[case::negative_below_half(-1.4, -1.0)]
#[case::tie_to_even_up(1.5, 2.0)]
#[case::tie_to_even_down(2.5, 2.0)]
#[case::negative_tie_to_even_up(-1.5, -2.0)]
#[case::negative_tie_to_even_down(-2.5, -2.0)]
#[case::half_to_zero(0.5, 0.0)]
#[case::integer_unchanged(7.0, 7.0)]
fn execute_when_round_even_f32_then_nearest_with_ties_to_even(
    #[case] input: f32,
    #[case] expected: f32,
) {
    assert_eq!(
        crate::common::run_and_read_f32(&round_even_f32_bytecode(), 1, &[input]),
        expected
    );
}

#[rstest]
#[case::above_half(3.7, 4.0)]
#[case::negative_above_half(-3.7, -4.0)]
#[case::tie_to_even_up(3.5, 4.0)]
#[case::tie_to_even_down(2.5, 2.0)]
#[case::negative_tie_to_even_down(-2.5, -2.0)]
#[case::beyond_i64_range_unchanged(1.5e300, 1.5e300)]
fn execute_when_round_even_f64_then_nearest_with_ties_to_even(
    #[case] input: f64,
    #[case] expected: f64,
) {
    assert_eq!(
        crate::common::run_and_read_f64(&round_even_f64_bytecode(), 1, &[input]),
        expected
    );
}

#[test]
fn execute_when_round_even_f32_nan_then_nan() {
    let r = crate::common::run_and_read_f32(&round_even_f32_bytecode(), 1, &[f32::NAN]);
    assert!(r.is_nan(), "rounding NaN must give NaN, got {r}");
}

#[test]
fn execute_when_round_even_f64_infinity_then_infinity() {
    assert_eq!(
        crate::common::run_and_read_f64(&round_even_f64_bytecode(), 1, &[f64::NEG_INFINITY]),
        f64::NEG_INFINITY
    );
}
