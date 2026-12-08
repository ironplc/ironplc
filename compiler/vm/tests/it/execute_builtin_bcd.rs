//! VM tests for the BCD conversion builtins under behavior policies
//! (ADR-0049), including the VM-owned conformance tests for the BCD section
//! of `specs/design/behavior-policies.md` (`REQ-BP-vm-013` to `-016`).
//!
//! Each conversion is pinned here at the instruction level, every width
//! under every alternative, so the semantics are independent of the
//! compiler; codegen's `end_to_end_bcd` covers them from source. The rest is
//! what only hand-assembled bytecode reaches: an ID inside the block that
//! names no conversion, and the func_ids from before the policies.

use ironplc_container::builtin::bcd::{self, Conversion, Width};
use ironplc_container::opcode;
use ironplc_container::policy::{BcdInvalidDigit, BcdOverflow};
use ironplc_container::{ContainerBuilder, FunctionId, VarIndex};
use ironplc_vm::error::Trap;
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::common::VmBuffers;

/// Runs the builtin `func_id` on `operand`, loaded as an I64 slot when
/// `operand_is_64` and an I32 slot otherwise, and stores the result at the
/// slot width `result_is_64` names. Returns the result's bits, or the trap.
fn run(func_id: u16, operand: u64, operand_is_64: bool, result_is_64: bool) -> Result<u64, Trap> {
    let [id_lo, id_hi] = func_id.to_le_bytes();
    let load = if operand_is_64 {
        opcode::LOAD_CONST_I64
    } else {
        opcode::LOAD_CONST_I32
    };
    let store = if result_is_64 {
        opcode::STORE_VAR_I64
    } else {
        opcode::STORE_VAR_I32
    };
    #[rustfmt::skip]
    let bytecode = vec![
        load, 0x00, 0x00,              // pool[0]
        opcode::BUILTIN, id_lo, id_hi,
        store, 0x00, 0x00,             // var[0]
        opcode::RET_VOID,
    ];
    let builder = ContainerBuilder::new().num_variables(1);
    let builder = if operand_is_64 {
        builder.add_i64_constant(operand as i64)
    } else {
        builder.add_i32_constant(operand as u32 as i32)
    };
    let c = builder
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 1, 0)
        .add_function(FunctionId::SCAN, &bytecode, 16, 1, 0)
        .init_function_id(FunctionId::INIT)
        .entry_function_id(FunctionId::SCAN)
        .max_call_depth(1)
        .build();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
    vm.run_round(0).map_err(|fault| fault.trap)?;
    Ok(if result_is_64 {
        vm.read_variable_i64(VarIndex::new(0)).unwrap() as u64
    } else {
        vm.read_variable(VarIndex::new(0)).unwrap() as u32 as u64
    })
}

/// Runs `BCD_TO_INT` of a bit string of `width` under `invalid_digit`. The
/// bit string and the value are I32 slots up to 32 bits and I64 slots at 64.
fn bcd_to_int(width: Width, invalid_digit: BcdInvalidDigit, bits: u64) -> Result<u64, Trap> {
    let wide = width == Width::B64;
    let func_id = bcd::func_id(Conversion::BcdToInt(invalid_digit), width);
    run(func_id, bits, wide, wide)
}

/// Runs `INT_TO_BCD` to a bit string of `width` under `overflow`. The value
/// is an I64 slot at every width; the bit string is an I32 slot up to 32
/// bits and an I64 slot at 64.
fn int_to_bcd(width: Width, overflow: BcdOverflow, value: u64) -> Result<u64, Trap> {
    let func_id = bcd::func_id(Conversion::IntToBcd(overflow), width);
    run(func_id, value, true, width == Width::B64)
}

/// REQ-BP-vm-013: a bit string whose every nibble is 0 to 9 decodes to the
/// number its digits spell, most significant first, under every
/// alternative; bits above the width in an I32 slot are not read.
#[spec_test(REQ_BP_vm_013)]
#[rstest]
#[case::byte_zero(Width::B8, 0x00, 0)]
#[case::byte(Width::B8, 0x25, 25)]
#[case::byte_max(Width::B8, 0x99, 99)]
#[case::byte_ignores_higher_bits(Width::B8, 0x1F25, 25)]
#[case::word_standard_example(Width::B16, 0x0369, 369)]
#[case::word_max(Width::B16, 0x9999, 9999)]
#[case::word_ignores_higher_bits(Width::B16, 0xA_0369, 369)]
#[case::dword(Width::B32, 0x1234_5678, 12_345_678)]
#[case::dword_max(Width::B32, 0x9999_9999, 99_999_999)]
#[case::lword(Width::B64, 0x1234_5678_9012_3456, 1_234_567_890_123_456)]
#[case::lword_max(Width::B64, 0x9999_9999_9999_9999, 9_999_999_999_999_999)]
fn vm_spec_req_bp_013_bcd_to_int_when_valid_then_decimal_value(
    #[case] width: Width,
    #[case] bits: u64,
    #[case] expected: u64,
    #[values(
        BcdInvalidDigit::Trap,
        BcdInvalidDigit::Zero,
        BcdInvalidDigit::DigitValue
    )]
    invalid_digit: BcdInvalidDigit,
) {
    assert_eq!(bcd_to_int(width, invalid_digit, bits), Ok(expected));
}

/// REQ-BP-vm-014: a nibble above 9 traps V4008 naming the width and the bit
/// string under `trap`, makes the result 0 under `zero`, and counts at its
/// own value under `digit-value`.
#[spec_test(REQ_BP_vm_014)]
#[rstest]
#[case::byte_low_nibble(Width::B8, 0x1A, 20)]
#[case::byte_high_nibble(Width::B8, 0xF0, 150)]
#[case::byte_all(Width::B8, 0xFF, 165)]
#[case::word(Width::B16, 0xF000, 15_000)]
#[case::dword_all(Width::B32, 0xFFFF_FFFF, 166_666_665)]
#[case::lword_low_nibble(Width::B64, 0x0000_0000_0000_000A, 10)]
#[case::lword_all(Width::B64, u64::MAX, 16_666_666_666_666_665)]
fn vm_spec_req_bp_014_bcd_to_int_when_nibble_above_9_then_alternative(
    #[case] width: Width,
    #[case] bits: u64,
    #[case] digit_value: u64,
) {
    let trap = bcd_to_int(width, BcdInvalidDigit::Trap, bits).unwrap_err();
    assert_eq!(trap, Trap::BcdInvalidDigit { width, bits });
    assert_eq!(trap.v_code(), "V4008");
    assert_eq!(trap.exit_code(), 1);
    assert_eq!(bcd_to_int(width, BcdInvalidDigit::Zero, bits), Ok(0));
    assert_eq!(
        bcd_to_int(width, BcdInvalidDigit::DigitValue, bits),
        Ok(digit_value)
    );
}

/// REQ-BP-vm-015 (first half): a value with no more digits than the bit
/// string holds encodes as its digits, one per nibble, under both
/// alternatives.
#[spec_test(REQ_BP_vm_015)]
#[rstest]
#[case::byte_zero(Width::B8, 0, 0x00)]
#[case::byte_standard_example(Width::B8, 25, 0x25)]
#[case::byte_max(Width::B8, 99, 0x99)]
#[case::word(Width::B16, 369, 0x0369)]
#[case::word_max(Width::B16, 9999, 0x9999)]
#[case::dword_max(Width::B32, 99_999_999, 0x9999_9999)]
#[case::lword(Width::B64, 1_234_567_890_123_456, 0x1234_5678_9012_3456)]
#[case::lword_max(Width::B64, 9_999_999_999_999_999, 0x9999_9999_9999_9999)]
fn vm_spec_req_bp_015_int_to_bcd_when_fits_then_digits(
    #[case] width: Width,
    #[case] value: u64,
    #[case] expected: u64,
    #[values(BcdOverflow::Trap, BcdOverflow::LowDigits)] overflow: BcdOverflow,
) {
    assert_eq!(int_to_bcd(width, overflow, value), Ok(expected));
}

/// REQ-BP-vm-015 (second half): a value with more digits than the bit string
/// holds traps V4009 naming the width and the value under `trap`, and keeps
/// its low digits under `low-digits`.
#[spec_test(REQ_BP_vm_015)]
#[rstest]
#[case::byte_one_past(Width::B8, 100, 0x00)]
#[case::byte(Width::B8, 123, 0x23)]
#[case::byte_from_minus_one(Width::B8, 255, 0x55)]
#[case::word_one_past(Width::B16, 10_000, 0x0000)]
#[case::word_from_minus_one(Width::B16, 65_535, 0x5535)]
#[case::dword_one_past(Width::B32, 100_000_000, 0x0000_0000)]
#[case::dword_from_minus_one(Width::B32, 4_294_967_295, 0x9496_7295)]
#[case::lword_one_past(Width::B64, 10_000_000_000_000_000, 0)]
#[case::lword_from_minus_one(Width::B64, u64::MAX, 0x6744_0737_0955_1615)]
fn vm_spec_req_bp_015_int_to_bcd_when_too_many_digits_then_alternative(
    #[case] width: Width,
    #[case] value: u64,
    #[case] low_digits: u64,
) {
    let trap = int_to_bcd(width, BcdOverflow::Trap, value).unwrap_err();
    assert_eq!(trap, Trap::BcdOverflow { width, value });
    assert_eq!(trap.v_code(), "V4009");
    assert_eq!(trap.exit_code(), 1);
    assert_eq!(
        int_to_bcd(width, BcdOverflow::LowDigits, value),
        Ok(low_digits)
    );
}

/// REQ-BP-vm-016 (first half): an ID inside the block that names no
/// conversion is an unknown builtin like any other unassigned ID (ADR-0049
/// rule 6).
#[spec_test(REQ_BP_vm_016)]
#[rstest]
#[case::decode_spare(0x0503)]
#[case::encode_spare(0x0512)]
#[case::last_in_block(0x051F)]
fn execute_when_id_in_bcd_block_names_no_conversion_then_v9007(#[case] func_id: u16) {
    assert_eq!(
        run(func_id, 0x25, true, true),
        Err(Trap::InvalidBuiltinFunction(FunctionId::new(func_id)))
    );
}

/// REQ-BP-vm-016 (second half): the func_ids from before the policies run as
/// they did, so a container compiled before the block runs unchanged: a
/// nibble above 9 counts as 0, and a value with too many digits keeps its
/// low digits.
#[spec_test(REQ_BP_vm_016)]
#[rstest]
#[case::decode_byte_valid(opcode::builtin::BCD_TO_INT_8, 0x25, false, 25)]
#[case::decode_byte_invalid_nibble(opcode::builtin::BCD_TO_INT_8, 0x1A, false, 10)]
#[case::decode_word_invalid_nibble(opcode::builtin::BCD_TO_INT_16, 0x0F69, false, 69)]
#[case::decode_dword_invalid_nibble(opcode::builtin::BCD_TO_INT_32, 0xA000_0001, false, 1)]
#[case::decode_lword_invalid_nibble(opcode::builtin::BCD_TO_INT_64, 0xB, true, 0)]
#[case::encode_byte(opcode::builtin::INT_TO_BCD_8, 123, false, 0x23)]
#[case::encode_word(opcode::builtin::INT_TO_BCD_16, 12_345, false, 0x2345)]
#[case::encode_dword(opcode::builtin::INT_TO_BCD_32, 123_456_789, false, 0x2345_6789)]
#[case::encode_lword(opcode::builtin::INT_TO_BCD_64, 12_345, true, 0x1_2345)]
fn execute_when_bcd_func_id_from_before_policies_then_runs_as_before(
    #[case] func_id: u16,
    #[case] operand: u64,
    #[case] wide: bool,
    #[case] expected: u64,
) {
    assert_eq!(run(func_id, operand, wide, wide), Ok(expected));
}
