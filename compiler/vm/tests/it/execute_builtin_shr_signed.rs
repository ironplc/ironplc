//! VM tests for the `SHR_SIGNED_*` builtins: a count past the operation width,
//! and a negative value under each alternative whatever the count.
//!
//! The values a program sees are covered by `end_to_end_integer_shift.rs`.

use ironplc_vm::error::Trap;
use rstest::rstest;
use spec_test_macro::spec_test;

const TRAP: u8 = 0x20;
const SIGN_FILL: u8 = 0x21;

/// `value` shifted right by `count` by the builtin `0x05 <func_id_low>`,
/// stored in var[0].
#[rustfmt::skip]
fn bytecode(func_id_low: u8) -> Vec<u8> {
    vec![
        0x00, 0x00, 0x00,         // LOAD_CONST_I32 pool[0] (value)
        0x00, 0x01, 0x00,         // LOAD_CONST_I32 pool[1] (count)
        0x94, func_id_low, 0x05,  // BUILTIN SHR_SIGNED_I32_*
        0x10, 0x00, 0x00,         // STORE_VAR_I32 var[0]
        0x8C,                     // RET_VOID
    ]
}

/// REQ-BS-vm-001: the alternatives agree on a value that is not negative.
#[spec_test(REQ_BS_vm_001)]
#[rstest]
#[case::by_one(8, 1, 4)]
#[case::largest(i32::MAX, 30, 1)]
#[case::count_is_width(8, 32, 8)]
#[case::zero(0, 5, 0)]
fn execute_when_shr_signed_i32_not_negative_then_shifts(
    #[case] value: i32,
    #[case] count: i32,
    #[case] expected: i32,
    #[values(TRAP, SIGN_FILL)] func_id_low: u8,
) {
    assert_eq!(
        crate::common::run_and_read_i32(&bytecode(func_id_low), 1, &[value, count]),
        expected
    );
}

/// REQ-BS-vm-001: under `trap` a negative value traps, also when the count
/// is 0.
#[spec_test(REQ_BS_vm_001)]
#[rstest]
#[case::by_one(-8, 1)]
#[case::by_zero(-1, 0)]
fn execute_when_shr_signed_i32_trap_and_negative_then_trap(#[case] value: i32, #[case] count: i32) {
    assert_eq!(
        crate::common::run_and_expect_trap_i32(&bytecode(TRAP), 1, &[value, count]),
        Trap::NegativeShiftRight
    );
}

/// REQ-BS-vm-001: under `sign-fill` a negative value stays negative.
#[spec_test(REQ_BS_vm_001)]
#[rstest]
#[case::by_one(-8, 1, -4)]
#[case::smallest(i32::MIN, 31, -1)]
#[case::count_is_width(-8, 32, -8)]
fn execute_when_shr_signed_i32_sign_fill_and_negative_then_keeps_sign(
    #[case] value: i32,
    #[case] count: i32,
    #[case] expected: i32,
) {
    assert_eq!(
        crate::common::run_and_read_i32(&bytecode(SIGN_FILL), 1, &[value, count]),
        expected
    );
}
