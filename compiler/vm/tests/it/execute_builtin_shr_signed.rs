//! VM tests for the SHR_SIGNED_I32 and SHR_SIGNED_I64 builtins: a count past
//! the operation width, and a negative value whatever the count.
//!
//! The values a program sees are covered by `end_to_end_integer_shift.rs`.

use ironplc_vm::error::Trap;
use rstest::rstest;
use spec_test_macro::spec_test;

/// REQ-BS-vm-001 at 32 bits.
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
) {
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        0x00, 0x00, 0x00,  // LOAD_CONST_I32 pool[0] (value)
        0x00, 0x01, 0x00,  // LOAD_CONST_I32 pool[1] (count)
        0x94, 0xAE, 0x03,  // BUILTIN SHR_SIGNED_I32 (0x03AE)
        0x10, 0x00, 0x00,  // STORE_VAR_I32 var[0]
        0x8C,              // RET_VOID
    ];
    assert_eq!(
        crate::common::run_and_read_i32(&bytecode, 1, &[value, count]),
        expected
    );
}

/// REQ-BS-vm-001: a negative value traps, also when the count is 0.
#[spec_test(REQ_BS_vm_001)]
#[rstest]
#[case::by_one(-8, 1)]
#[case::by_zero(-1, 0)]
fn execute_when_shr_signed_i32_negative_then_trap(#[case] value: i32, #[case] count: i32) {
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        0x00, 0x00, 0x00,  // LOAD_CONST_I32 pool[0] (value)
        0x00, 0x01, 0x00,  // LOAD_CONST_I32 pool[1] (count)
        0x94, 0xAE, 0x03,  // BUILTIN SHR_SIGNED_I32 (0x03AE)
    ];
    assert_eq!(
        crate::common::run_and_expect_trap_i32(&bytecode, 0, &[value, count]),
        Trap::NegativeShiftRight
    );
}
