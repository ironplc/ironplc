//! Wire-format test suite — the canonical guard against accidental
//! changes to the on-disk bytecode encoding.
//!
//! ## Scope
//!
//! Behavioural codegen tests (in `compile_*.rs`) verify that the right
//! opcodes are emitted in the right order. They are *symbolic*: they
//! talk about `LOAD_VAR_I32` by name, not by byte value. That is the
//! right level for testing codegen behaviour, but it would let a
//! silent renumbering of an opcode pass undetected.
//!
//! This file is the **single canonical source of wire-format truth**.
//! It pins:
//!
//! 1. **Every opcode constant's byte value.** A renumber that changes
//!    `LOAD_VAR_I32` from 0x0C to 0x0D fails exactly one test here
//!    with a clear `expected 0x0C, found 0x0D` message — instead of
//!    cascading into ~30 confusing diffs across `compile_*.rs`.
//! 2. **The structured `[op_class:6][type:2]` encoding scheme.** For
//!    op-classes with multiple type variants (e.g. LOAD_VAR_*), the
//!    high 6 bits are constant within the family and the low 2 bits
//!    encode the type tag. A renumber that violates the scheme is
//!    caught here even if every byte value is internally consistent.
//! 3. **Per-shape golden encodings.** A handful of small programs
//!    compile to known-exact byte sequences, guarding operand widths,
//!    little-endian operand encoding, and per-shape layout.

use ironplc_container::opcode;
use ironplc_parser::options::CompilerOptions;

use crate::common::parse_and_compile;

// ---------------------------------------------------------------------------
// 1. Opcode-byte pinning.
//
// One test per op-class family. Each asserts the **literal byte value**
// of every constant in that family. Grouping by family keeps the diff
// small when a single family is renumbered.
// ---------------------------------------------------------------------------

#[test]
fn opcode_constants_when_load_const_family_then_pinned_bytes() {
    assert_eq!(opcode::LOAD_CONST_I32, 0x00);
    assert_eq!(opcode::LOAD_CONST_I64, 0x01);
    assert_eq!(opcode::LOAD_CONST_F32, 0x02);
    assert_eq!(opcode::LOAD_CONST_F64, 0x03);
}

#[test]
fn opcode_constants_when_load_bool_family_then_pinned_bytes() {
    assert_eq!(opcode::LOAD_FALSE, 0x04);
    assert_eq!(opcode::LOAD_TRUE, 0x05);
}

#[test]
fn opcode_constants_when_load_const_str_then_pinned_byte() {
    assert_eq!(opcode::LOAD_CONST_STR, 0x08);
}

#[test]
fn opcode_constants_when_load_var_family_then_pinned_bytes() {
    assert_eq!(opcode::LOAD_VAR_I32, 0x0C);
    assert_eq!(opcode::LOAD_VAR_I64, 0x0D);
    assert_eq!(opcode::LOAD_VAR_F32, 0x0E);
    assert_eq!(opcode::LOAD_VAR_F64, 0x0F);
}

#[test]
fn opcode_constants_when_store_var_family_then_pinned_bytes() {
    assert_eq!(opcode::STORE_VAR_I32, 0x10);
    assert_eq!(opcode::STORE_VAR_I64, 0x11);
    assert_eq!(opcode::STORE_VAR_F32, 0x12);
    assert_eq!(opcode::STORE_VAR_F64, 0x13);
}

#[test]
fn opcode_constants_when_indirect_then_pinned_bytes() {
    assert_eq!(opcode::LOAD_INDIRECT, 0x14);
    assert_eq!(opcode::STORE_INDIRECT, 0x18);
}

#[test]
fn opcode_constants_when_trunc_family_then_pinned_bytes() {
    assert_eq!(opcode::TRUNC_I8, 0x1C);
    assert_eq!(opcode::TRUNC_U8, 0x1D);
    assert_eq!(opcode::TRUNC_I16, 0x1E);
    assert_eq!(opcode::TRUNC_U16, 0x1F);
}

#[test]
fn opcode_constants_when_arith_family_then_pinned_bytes() {
    // ADD (op_class 0x08).
    assert_eq!(opcode::ADD_I32, 0x20);
    assert_eq!(opcode::ADD_I64, 0x21);
    assert_eq!(opcode::ADD_F32, 0x22);
    assert_eq!(opcode::ADD_F64, 0x23);
    // SUB (0x09).
    assert_eq!(opcode::SUB_I32, 0x24);
    assert_eq!(opcode::SUB_I64, 0x25);
    assert_eq!(opcode::SUB_F32, 0x26);
    assert_eq!(opcode::SUB_F64, 0x27);
    // MUL (0x0A).
    assert_eq!(opcode::MUL_I32, 0x28);
    assert_eq!(opcode::MUL_I64, 0x29);
    assert_eq!(opcode::MUL_F32, 0x2A);
    assert_eq!(opcode::MUL_F64, 0x2B);
    // NEG (0x0B).
    assert_eq!(opcode::NEG_I32, 0x2C);
    assert_eq!(opcode::NEG_I64, 0x2D);
    assert_eq!(opcode::NEG_F32, 0x2E);
    assert_eq!(opcode::NEG_F64, 0x2F);
    // DIV signed (0x0C).
    assert_eq!(opcode::DIV_I32, 0x30);
    assert_eq!(opcode::DIV_I64, 0x31);
    assert_eq!(opcode::DIV_F32, 0x32);
    assert_eq!(opcode::DIV_F64, 0x33);
    // DIV unsigned (0x0D, only int variants).
    assert_eq!(opcode::DIV_U32, 0x34);
    assert_eq!(opcode::DIV_U64, 0x35);
    // MOD signed (0x0E, int only).
    assert_eq!(opcode::MOD_I32, 0x38);
    assert_eq!(opcode::MOD_I64, 0x39);
    // MOD unsigned (0x0F, int only).
    assert_eq!(opcode::MOD_U32, 0x3C);
    assert_eq!(opcode::MOD_U64, 0x3D);
}

#[test]
fn opcode_constants_when_cmp_family_then_pinned_bytes() {
    // EQ (0x10).
    assert_eq!(opcode::EQ_I32, 0x40);
    assert_eq!(opcode::EQ_I64, 0x41);
    assert_eq!(opcode::EQ_F32, 0x42);
    assert_eq!(opcode::EQ_F64, 0x43);
    // NE (0x11).
    assert_eq!(opcode::NE_I32, 0x44);
    assert_eq!(opcode::NE_I64, 0x45);
    assert_eq!(opcode::NE_F32, 0x46);
    assert_eq!(opcode::NE_F64, 0x47);
    // LT signed (0x12).
    assert_eq!(opcode::LT_I32, 0x48);
    assert_eq!(opcode::LT_I64, 0x49);
    assert_eq!(opcode::LT_F32, 0x4A);
    assert_eq!(opcode::LT_F64, 0x4B);
    // LE signed (0x13).
    assert_eq!(opcode::LE_I32, 0x4C);
    assert_eq!(opcode::LE_I64, 0x4D);
    assert_eq!(opcode::LE_F32, 0x4E);
    assert_eq!(opcode::LE_F64, 0x4F);
    // GT signed (0x14).
    assert_eq!(opcode::GT_I32, 0x50);
    assert_eq!(opcode::GT_I64, 0x51);
    assert_eq!(opcode::GT_F32, 0x52);
    assert_eq!(opcode::GT_F64, 0x53);
    // GE signed (0x15).
    assert_eq!(opcode::GE_I32, 0x54);
    assert_eq!(opcode::GE_I64, 0x55);
    assert_eq!(opcode::GE_F32, 0x56);
    assert_eq!(opcode::GE_F64, 0x57);
    // Unsigned LT/LE/GT/GE (0x16..0x19, int only).
    assert_eq!(opcode::LT_U32, 0x58);
    assert_eq!(opcode::LT_U64, 0x59);
    assert_eq!(opcode::LE_U32, 0x5C);
    assert_eq!(opcode::LE_U64, 0x5D);
    assert_eq!(opcode::GT_U32, 0x60);
    assert_eq!(opcode::GT_U64, 0x61);
    assert_eq!(opcode::GE_U32, 0x64);
    assert_eq!(opcode::GE_U64, 0x65);
}

#[test]
fn opcode_constants_when_bitwise_family_then_pinned_bytes() {
    assert_eq!(opcode::BIT_AND_32, 0x68);
    assert_eq!(opcode::BIT_AND_64, 0x69);
    assert_eq!(opcode::BIT_OR_32, 0x6C);
    assert_eq!(opcode::BIT_OR_64, 0x6D);
    assert_eq!(opcode::BIT_XOR_32, 0x70);
    assert_eq!(opcode::BIT_XOR_64, 0x71);
    assert_eq!(opcode::BIT_NOT_32, 0x74);
    assert_eq!(opcode::BIT_NOT_64, 0x75);
}

#[test]
fn opcode_constants_when_bool_family_then_pinned_bytes() {
    // BOOL_OP consolidates AND/OR/XOR/NOT in the type-tag slots
    // (0..3) of op-class 0x1E.
    assert_eq!(opcode::BOOL_AND, 0x78);
    assert_eq!(opcode::BOOL_OR, 0x79);
    assert_eq!(opcode::BOOL_XOR, 0x7A);
    assert_eq!(opcode::BOOL_NOT, 0x7B);
}

#[test]
fn opcode_constants_when_control_flow_then_pinned_bytes() {
    assert_eq!(opcode::JMP, 0x7C);
    assert_eq!(opcode::JMP_IF_NOT, 0x80);
    assert_eq!(opcode::CALL, 0x84);
    assert_eq!(opcode::RET, 0x88);
    assert_eq!(opcode::RET_VOID, 0x8C);
}

#[test]
fn opcode_constants_when_stack_op_family_then_pinned_bytes() {
    // STACK_OP consolidates POP/DUP/SWAP in type-tag slots 0..2.
    assert_eq!(opcode::POP, 0x90);
    assert_eq!(opcode::DUP, 0x91);
    assert_eq!(opcode::SWAP, 0x92);
}

#[test]
fn opcode_constants_when_builtin_then_pinned_byte() {
    assert_eq!(opcode::BUILTIN, 0x94);
}

#[test]
fn builtin_func_ids_when_unnamed_arithmetic_builtins_then_pinned_values() {
    // The __TRUNC/__MOD lowering targets are permanent compiler/VM ABI:
    // containers encode these func_ids directly, so the values are
    // wire-format commitments and must never change.
    assert_eq!(opcode::builtin::TRUNC_F64, 0x03A3);
    assert_eq!(opcode::builtin::MOD_F64, 0x03A4);
    assert_eq!(opcode::builtin::TRUNC_F32, 0x03A5);
    assert_eq!(opcode::builtin::MOD_F32, 0x03A6);
}

#[test]
fn builtin_func_ids_when_round_even_builtins_then_pinned_values() {
    // The rounding an explicit conversion from a real to an integer emits
    // before its conversion builtin: permanent compiler/VM ABI, like every
    // func_id a container encodes.
    assert_eq!(opcode::builtin::ROUND_EVEN_F32, 0x03AC);
    assert_eq!(opcode::builtin::ROUND_EVEN_F64, 0x03AD);
    assert_eq!(opcode::builtin::SHR_SIGNED_I32_TRAP, 0x0520);
    assert_eq!(opcode::builtin::SHR_SIGNED_I32_SIGN_FILL, 0x0521);
    assert_eq!(opcode::builtin::SHR_SIGNED_I64_TRAP, 0x0524);
    assert_eq!(opcode::builtin::SHR_SIGNED_I64_SIGN_FILL, 0x0525);
}

#[test]
fn builtin_func_ids_when_number_to_string_builtins_then_pinned_values() {
    // The conversions to a STRING: permanent compiler/VM ABI, like every
    // func_id a container encodes. 0x039F and 0x03A1 are retired and never
    // reused.
    assert_eq!(opcode::builtin::CONV_I32_TO_STR, 0x039D);
    assert_eq!(opcode::builtin::CONV_U32_TO_STR, 0x039E);
    assert_eq!(opcode::builtin::CONV_F32_TO_STR, 0x03A0);
    assert_eq!(opcode::builtin::CONV_I64_TO_STR, 0x03AE);
    assert_eq!(opcode::builtin::CONV_U64_TO_STR, 0x03AF);
    assert_eq!(opcode::builtin::CONV_F64_TO_STR, 0x03B0);
    assert_eq!(opcode::builtin::CONV_TIME_TO_STR, 0x03B1);
    assert_eq!(opcode::builtin::CONV_UTIME_TO_STR, 0x03B2);
    assert_eq!(opcode::builtin::CONV_LTIME_TO_STR, 0x03B3);
    assert_eq!(opcode::builtin::CONV_ULTIME_TO_STR, 0x03B4);
    assert_eq!(opcode::builtin::CONV_TOD_TO_STR, 0x03B5);
    assert_eq!(opcode::builtin::CONV_DATE_TO_STR, 0x03B6);
    assert_eq!(opcode::builtin::CONV_DT_TO_STR, 0x03B7);
}

#[test]
fn builtin_func_ids_when_string_to_u32_policy_block_then_pinned_values() {
    // The STRING_TO_<numeric> policy block (ADR-0049): each row is a
    // permanent compiler/VM commitment, laid out as
    // BASE + target * 8 + non_numeric * 2 + failure.
    assert_eq!(opcode::builtin::str_to_num::BASE, 0x0480);
    assert_eq!(opcode::builtin::str_to_num::END, 0x04FF);
    assert_eq!(opcode::builtin::CONV_STR_TO_U32_REJECT_TRAP, 0x0480);
    assert_eq!(opcode::builtin::CONV_STR_TO_U32_REJECT_ZERO, 0x0481);
    assert_eq!(
        opcode::builtin::CONV_STR_TO_U32_IGNORE_TRAILING_TRAP,
        0x0482
    );
    assert_eq!(
        opcode::builtin::CONV_STR_TO_U32_IGNORE_TRAILING_ZERO,
        0x0483
    );
    assert_eq!(
        opcode::builtin::CONV_STR_TO_U32_IGNORE_SURROUNDING_TRAP,
        0x0484
    );
    assert_eq!(
        opcode::builtin::CONV_STR_TO_U32_IGNORE_SURROUNDING_ZERO,
        0x0485
    );
}

#[test]
fn builtin_func_ids_when_string_to_int_policy_block_then_pinned_values() {
    // The other integer targets of the STRING_TO_<numeric> block, at the
    // positions the block reserves: even positions unsigned, the odd
    // position after each its signed counterpart, in width order 32, 8, 16,
    // 64.
    use opcode::builtin::*;
    assert_eq!(CONV_STR_TO_I32_REJECT_TRAP, 0x0488);
    assert_eq!(CONV_STR_TO_I32_REJECT_ZERO, 0x0489);
    assert_eq!(CONV_STR_TO_I32_IGNORE_TRAILING_TRAP, 0x048A);
    assert_eq!(CONV_STR_TO_I32_IGNORE_TRAILING_ZERO, 0x048B);
    assert_eq!(CONV_STR_TO_I32_IGNORE_SURROUNDING_TRAP, 0x048C);
    assert_eq!(CONV_STR_TO_I32_IGNORE_SURROUNDING_ZERO, 0x048D);

    assert_eq!(CONV_STR_TO_U8_REJECT_TRAP, 0x0490);
    assert_eq!(CONV_STR_TO_U8_REJECT_ZERO, 0x0491);
    assert_eq!(CONV_STR_TO_U8_IGNORE_TRAILING_TRAP, 0x0492);
    assert_eq!(CONV_STR_TO_U8_IGNORE_TRAILING_ZERO, 0x0493);
    assert_eq!(CONV_STR_TO_U8_IGNORE_SURROUNDING_TRAP, 0x0494);
    assert_eq!(CONV_STR_TO_U8_IGNORE_SURROUNDING_ZERO, 0x0495);

    assert_eq!(CONV_STR_TO_I8_REJECT_TRAP, 0x0498);
    assert_eq!(CONV_STR_TO_I8_REJECT_ZERO, 0x0499);
    assert_eq!(CONV_STR_TO_I8_IGNORE_TRAILING_TRAP, 0x049A);
    assert_eq!(CONV_STR_TO_I8_IGNORE_TRAILING_ZERO, 0x049B);
    assert_eq!(CONV_STR_TO_I8_IGNORE_SURROUNDING_TRAP, 0x049C);
    assert_eq!(CONV_STR_TO_I8_IGNORE_SURROUNDING_ZERO, 0x049D);

    assert_eq!(CONV_STR_TO_U16_REJECT_TRAP, 0x04A0);
    assert_eq!(CONV_STR_TO_U16_REJECT_ZERO, 0x04A1);
    assert_eq!(CONV_STR_TO_U16_IGNORE_TRAILING_TRAP, 0x04A2);
    assert_eq!(CONV_STR_TO_U16_IGNORE_TRAILING_ZERO, 0x04A3);
    assert_eq!(CONV_STR_TO_U16_IGNORE_SURROUNDING_TRAP, 0x04A4);
    assert_eq!(CONV_STR_TO_U16_IGNORE_SURROUNDING_ZERO, 0x04A5);

    assert_eq!(CONV_STR_TO_I16_REJECT_TRAP, 0x04A8);
    assert_eq!(CONV_STR_TO_I16_REJECT_ZERO, 0x04A9);
    assert_eq!(CONV_STR_TO_I16_IGNORE_TRAILING_TRAP, 0x04AA);
    assert_eq!(CONV_STR_TO_I16_IGNORE_TRAILING_ZERO, 0x04AB);
    assert_eq!(CONV_STR_TO_I16_IGNORE_SURROUNDING_TRAP, 0x04AC);
    assert_eq!(CONV_STR_TO_I16_IGNORE_SURROUNDING_ZERO, 0x04AD);

    assert_eq!(CONV_STR_TO_U64_REJECT_TRAP, 0x04B0);
    assert_eq!(CONV_STR_TO_U64_REJECT_ZERO, 0x04B1);
    assert_eq!(CONV_STR_TO_U64_IGNORE_TRAILING_TRAP, 0x04B2);
    assert_eq!(CONV_STR_TO_U64_IGNORE_TRAILING_ZERO, 0x04B3);
    assert_eq!(CONV_STR_TO_U64_IGNORE_SURROUNDING_TRAP, 0x04B4);
    assert_eq!(CONV_STR_TO_U64_IGNORE_SURROUNDING_ZERO, 0x04B5);

    assert_eq!(CONV_STR_TO_I64_REJECT_TRAP, 0x04B8);
    assert_eq!(CONV_STR_TO_I64_REJECT_ZERO, 0x04B9);
    assert_eq!(CONV_STR_TO_I64_IGNORE_TRAILING_TRAP, 0x04BA);
    assert_eq!(CONV_STR_TO_I64_IGNORE_TRAILING_ZERO, 0x04BB);
    assert_eq!(CONV_STR_TO_I64_IGNORE_SURROUNDING_TRAP, 0x04BC);
    assert_eq!(CONV_STR_TO_I64_IGNORE_SURROUNDING_ZERO, 0x04BD);
}

#[test]
fn builtin_func_ids_when_string_to_real_policy_block_then_pinned_values() {
    // The real targets of the STRING_TO_<numeric> block, after the integer
    // targets: REAL at position 8, LREAL at 9.
    use opcode::builtin::*;
    assert_eq!(CONV_STR_TO_F32_REJECT_TRAP, 0x04C0);
    assert_eq!(CONV_STR_TO_F32_REJECT_ZERO, 0x04C1);
    assert_eq!(CONV_STR_TO_F32_IGNORE_TRAILING_TRAP, 0x04C2);
    assert_eq!(CONV_STR_TO_F32_IGNORE_TRAILING_ZERO, 0x04C3);
    assert_eq!(CONV_STR_TO_F32_IGNORE_SURROUNDING_TRAP, 0x04C4);
    assert_eq!(CONV_STR_TO_F32_IGNORE_SURROUNDING_ZERO, 0x04C5);

    assert_eq!(CONV_STR_TO_F64_REJECT_TRAP, 0x04C8);
    assert_eq!(CONV_STR_TO_F64_REJECT_ZERO, 0x04C9);
    assert_eq!(CONV_STR_TO_F64_IGNORE_TRAILING_TRAP, 0x04CA);
    assert_eq!(CONV_STR_TO_F64_IGNORE_TRAILING_ZERO, 0x04CB);
    assert_eq!(CONV_STR_TO_F64_IGNORE_SURROUNDING_TRAP, 0x04CC);
    assert_eq!(CONV_STR_TO_F64_IGNORE_SURROUNDING_ZERO, 0x04CD);
}

#[test]
fn opcode_constants_when_fb_family_then_pinned_bytes() {
    assert_eq!(opcode::FB_LOAD_INSTANCE, 0x98);
    assert_eq!(opcode::FB_STORE_PARAM, 0x9C);
    assert_eq!(opcode::FB_LOAD_PARAM, 0xA0);
    assert_eq!(opcode::FB_CALL, 0xA4);
}

#[test]
fn opcode_constants_when_method_call_then_pinned_byte() {
    assert_eq!(opcode::METHOD_CALL, 0xF8);
}

#[test]
fn opcode_constants_when_array_family_then_pinned_bytes() {
    assert_eq!(opcode::LOAD_ARRAY, 0xA8);
    // REF_ELEM is LOAD_ARRAY at type tag 1: the element's reference rather
    // than its value.
    assert_eq!(opcode::REF_ELEM, 0xA9);
    assert_eq!(opcode::STORE_ARRAY, 0xAC);
    assert_eq!(opcode::LOAD_ARRAY_DEREF, 0xB0);
    assert_eq!(opcode::STORE_ARRAY_DEREF, 0xB4);
    // COPY_REGION is STORE_ARRAY at type tag 1 -- the same op class, one
    // granularity coarser -- rather than an op class of its own.
    assert_eq!(opcode::COPY_REGION, 0xAD);
    // COPY_REGION_DEREF is its tag 2: the destination through a reference.
    assert_eq!(opcode::COPY_REGION_DEREF, 0xAE);
}

#[test]
fn opcode_constants_when_string_family_then_pinned_bytes() {
    assert_eq!(opcode::STR_INIT, 0xB8);
    assert_eq!(opcode::STR_LOAD_VAR, 0xBC);
    assert_eq!(opcode::STR_STORE_VAR, 0xC0);
    assert_eq!(opcode::LEN_STR, 0xC4);
    assert_eq!(opcode::FIND_STR, 0xC8);
    assert_eq!(opcode::REPLACE_STR, 0xCC);
    assert_eq!(opcode::INSERT_STR, 0xD0);
    assert_eq!(opcode::DELETE_STR, 0xD4);
    assert_eq!(opcode::LEFT_STR, 0xD8);
    assert_eq!(opcode::RIGHT_STR, 0xDC);
    assert_eq!(opcode::MID_STR, 0xE0);
    assert_eq!(opcode::CONCAT_STR, 0xE4);
}

#[test]
fn opcode_constants_when_string_array_family_then_pinned_bytes() {
    assert_eq!(opcode::STR_INIT_ARRAY, 0xE8);
    assert_eq!(opcode::STR_LOAD_ARRAY_ELEM, 0xEC);
    assert_eq!(opcode::STR_STORE_ARRAY_ELEM, 0xF0);
    // The deref forms are the element load and store at type tag 1: the
    // same access, with the array reached through a reference.
    assert_eq!(opcode::STR_LOAD_ARRAY_DEREF, 0xED);
    assert_eq!(opcode::STR_STORE_ARRAY_DEREF, 0xF1);
}

// ---------------------------------------------------------------------------
// 2. Encoding-scheme tests.
//
// These don't repeat the pinning above; they verify *structural*
// invariants of the `[op_class:6][type:2]` scheme. A renumbering that
// preserved every byte value but broke the scheme would be unusual,
// but a renumbering that broke a single family's invariants is
// plausible — these tests catch that.
// ---------------------------------------------------------------------------

#[test]
fn encoding_when_load_var_family_then_consistent_op_class() {
    // All LOAD_VAR_* share the same high 6 bits.
    let class = opcode::LOAD_VAR_I32 >> 2;
    assert_eq!(opcode::LOAD_VAR_I64 >> 2, class);
    assert_eq!(opcode::LOAD_VAR_F32 >> 2, class);
    assert_eq!(opcode::LOAD_VAR_F64 >> 2, class);
    // Low 2 bits map to type tag.
    assert_eq!(opcode::LOAD_VAR_I32 & 0b11, opcode::T_I32);
    assert_eq!(opcode::LOAD_VAR_I64 & 0b11, opcode::T_I64);
    assert_eq!(opcode::LOAD_VAR_F32 & 0b11, opcode::T_F32);
    assert_eq!(opcode::LOAD_VAR_F64 & 0b11, opcode::T_F64);
}

#[test]
fn encoding_when_store_var_family_then_consistent_op_class() {
    let class = opcode::STORE_VAR_I32 >> 2;
    assert_eq!(opcode::STORE_VAR_I64 >> 2, class);
    assert_eq!(opcode::STORE_VAR_F32 >> 2, class);
    assert_eq!(opcode::STORE_VAR_F64 >> 2, class);
    assert_eq!(opcode::STORE_VAR_I32 & 0b11, opcode::T_I32);
    assert_eq!(opcode::STORE_VAR_I64 & 0b11, opcode::T_I64);
    assert_eq!(opcode::STORE_VAR_F32 & 0b11, opcode::T_F32);
    assert_eq!(opcode::STORE_VAR_F64 & 0b11, opcode::T_F64);
}

#[test]
fn encoding_when_arithmetic_family_then_consistent_op_class() {
    for (i32_op, i64_op, f32_op, f64_op) in [
        (
            opcode::ADD_I32,
            opcode::ADD_I64,
            opcode::ADD_F32,
            opcode::ADD_F64,
        ),
        (
            opcode::SUB_I32,
            opcode::SUB_I64,
            opcode::SUB_F32,
            opcode::SUB_F64,
        ),
        (
            opcode::MUL_I32,
            opcode::MUL_I64,
            opcode::MUL_F32,
            opcode::MUL_F64,
        ),
        (
            opcode::NEG_I32,
            opcode::NEG_I64,
            opcode::NEG_F32,
            opcode::NEG_F64,
        ),
        (
            opcode::DIV_I32,
            opcode::DIV_I64,
            opcode::DIV_F32,
            opcode::DIV_F64,
        ),
    ] {
        let class = i32_op >> 2;
        assert_eq!(i64_op >> 2, class, "i64 vs i32 op_class mismatch");
        assert_eq!(f32_op >> 2, class, "f32 vs i32 op_class mismatch");
        assert_eq!(f64_op >> 2, class, "f64 vs i32 op_class mismatch");
        assert_eq!(i32_op & 0b11, opcode::T_I32);
        assert_eq!(i64_op & 0b11, opcode::T_I64);
        assert_eq!(f32_op & 0b11, opcode::T_F32);
        assert_eq!(f64_op & 0b11, opcode::T_F64);
    }
}

#[test]
fn encoding_when_comparison_family_then_consistent_op_class() {
    for (i32_op, i64_op, f32_op, f64_op) in [
        (
            opcode::EQ_I32,
            opcode::EQ_I64,
            opcode::EQ_F32,
            opcode::EQ_F64,
        ),
        (
            opcode::NE_I32,
            opcode::NE_I64,
            opcode::NE_F32,
            opcode::NE_F64,
        ),
        (
            opcode::LT_I32,
            opcode::LT_I64,
            opcode::LT_F32,
            opcode::LT_F64,
        ),
        (
            opcode::LE_I32,
            opcode::LE_I64,
            opcode::LE_F32,
            opcode::LE_F64,
        ),
        (
            opcode::GT_I32,
            opcode::GT_I64,
            opcode::GT_F32,
            opcode::GT_F64,
        ),
        (
            opcode::GE_I32,
            opcode::GE_I64,
            opcode::GE_F32,
            opcode::GE_F64,
        ),
    ] {
        let class = i32_op >> 2;
        assert_eq!(i64_op >> 2, class);
        assert_eq!(f32_op >> 2, class);
        assert_eq!(f64_op >> 2, class);
        assert_eq!(i32_op & 0b11, opcode::T_I32);
        assert_eq!(i64_op & 0b11, opcode::T_I64);
        assert_eq!(f32_op & 0b11, opcode::T_F32);
        assert_eq!(f64_op & 0b11, opcode::T_F64);
    }
}

#[test]
fn encoding_when_consolidated_op_class_then_type_tag_selects_member() {
    // BOOL_OP: op_class consolidates 4 family members in type-tag slots.
    let bool_class = opcode::BOOL_AND >> 2;
    assert_eq!(opcode::BOOL_OR >> 2, bool_class);
    assert_eq!(opcode::BOOL_XOR >> 2, bool_class);
    assert_eq!(opcode::BOOL_NOT >> 2, bool_class);
    assert_eq!(opcode::BOOL_AND & 0b11, 0);
    assert_eq!(opcode::BOOL_OR & 0b11, 1);
    assert_eq!(opcode::BOOL_XOR & 0b11, 2);
    assert_eq!(opcode::BOOL_NOT & 0b11, 3);

    // STACK_OP: similar consolidation for POP/DUP/SWAP.
    let stack_class = opcode::POP >> 2;
    assert_eq!(opcode::DUP >> 2, stack_class);
    assert_eq!(opcode::SWAP >> 2, stack_class);
    assert_eq!(opcode::POP & 0b11, 0);
    assert_eq!(opcode::DUP & 0b11, 1);
    assert_eq!(opcode::SWAP & 0b11, 2);
}

#[test]
fn encoding_when_op_class_census_taken_then_one_slot_free() {
    // The op-class field is 6 bits: 64 slots, and `encode_opcode` shifts
    // the class left by two, so a 65th class would alias another class's
    // bytes rather than fail. ADR-0033 planned on 23 free slots and the
    // family consolidations that would have bought them; only BOOL_OP and
    // STACK_OP were folded, so the real budget is one slot.
    //
    // This test is the tripwire that keeps the budget honest: spending
    // 0x3F fails here, and a 65th class fails to compile against the
    // assertion in `encode_opcode`.
    let mut classes: Vec<u8> = (0u8..=255)
        .filter(|&b| opcode::is_assigned(b))
        .map(|b| b >> 2)
        .collect();
    classes.sort_unstable();
    classes.dedup();

    let highest = *classes.last().expect("at least one op class is assigned");
    assert!(
        highest <= opcode::MAX_OP_CLASS,
        "op class 0x{highest:02X} does not fit the 6-bit field"
    );
    assert_eq!(classes.len(), 63, "op classes in use");
    assert_eq!(highest, 0x3E, "highest op class in use");
    assert_eq!(
        64 - classes.len(),
        1,
        "free op-class slots -- consolidate a family behind sub-opcode \
         dispatch before claiming another top-level operation"
    );
}

#[test]
fn encoding_when_decode_opcode_then_round_trips() {
    // The decode/encode helpers are part of the wire-format contract:
    // they let consumers (verifier, disassembler) interpret the byte
    // layout without per-opcode knowledge.
    for op in [
        opcode::LOAD_VAR_I32,
        opcode::STORE_VAR_F64,
        opcode::ADD_I64,
        opcode::EQ_F32,
        opcode::JMP,
        opcode::RET_VOID,
    ] {
        let (class, tag) = opcode::decode_opcode(op);
        assert_eq!(opcode::encode_opcode(class, tag), op);
        assert!(class < 64, "op_class must fit in 6 bits");
        assert!(tag < 4, "type_tag must fit in 2 bits");
    }
}

// ---------------------------------------------------------------------------
// 3. Golden encoding tests — one per shape in `instruction_size`.
//
// Each test compiles a tiny program that exercises a specific
// encoding shape and asserts the **exact** byte sequence. These guard
// operand widths, little-endian operand encoding, and per-shape
// layout. A change to any of these would fail here with a
// byte-for-byte diff.
// ---------------------------------------------------------------------------

/// Returns the bytecode of the program's main entry function.
fn bytecode_of(source: &str) -> Vec<u8> {
    let container = parse_and_compile(source, &CompilerOptions::default());
    container
        .code
        .get_function_bytecode(ironplc_container::FunctionId::new(1))
        .unwrap()
        .to_vec()
}

#[test]
fn wire_when_one_byte_arith_then_no_operand_bytes() {
    // SUB_I32 is a 1-byte op (opcode only, no operand).
    let bc = bytecode_of(
        "
PROGRAM main
  VAR
    a : DINT;
    b : DINT;
  END_VAR
  a := a - b;
END_PROGRAM
",
    );
    // Last 5 bytes: SUB_I32 (1) + STORE_VAR_I32 (3) + RET_VOID (1).
    let len = bc.len();
    assert_eq!(bc[len - 5], 0x24, "SUB_I32 is one byte at expected offset");
    assert_eq!(
        &bc[len - 4..len - 1],
        &[0x10, 0x00, 0x00],
        "STORE_VAR_I32 var:0"
    );
    assert_eq!(bc[len - 1], 0x8C, "RET_VOID");
}

#[test]
fn wire_when_three_byte_load_var_then_le_u16_operand() {
    // LOAD_VAR_I32 var:1 — opcode + LE u16 operand 0x0001.
    let bc = bytecode_of(
        "
PROGRAM main
  VAR
    a : DINT;
    b : DINT;
  END_VAR
  a := b;
END_PROGRAM
",
    );
    // First 3 bytes: LOAD_VAR_I32 followed by LE u16.
    assert_eq!(
        &bc[0..3],
        &[0x0C, 0x01, 0x00],
        "LOAD_VAR_I32 var:1 (LE u16)"
    );
}

#[test]
fn wire_when_three_byte_load_const_then_le_u16_pool_index() {
    // LOAD_CONST_I32 pool:0 — opcode + LE u16.
    let bc = bytecode_of(
        "
PROGRAM main
  VAR
    a : DINT;
  END_VAR
  a := 42;
END_PROGRAM
",
    );
    assert_eq!(&bc[0..3], &[0x00, 0x00, 0x00], "LOAD_CONST_I32 pool:0");
}

#[test]
fn wire_when_jmp_then_le_i16_signed_offset() {
    // WHILE loop with a non-fusable boolean-variable condition (so it
    // falls back to the LOAD_VAR + JMP_IF_NOT shape rather than the
    // fused CMP_BR_I32 path) validates LE i16 encoding for both
    // JMP_IF_NOT (forward) and JMP (backward).
    let bc = bytecode_of(
        "
PROGRAM main
  VAR
    flag : BOOL;
    x : DINT;
  END_VAR
  WHILE flag DO
    x := x - 1;
  END_WHILE;
END_PROGRAM
",
    );
    // Layout:
    //   0: LOAD_VAR_I32 var:0 (flag)
    //   3: JMP_IF_NOT +13 -> 19
    //   6: LOAD_VAR_I32 var:1 (x)
    //   9: LOAD_CONST_I32 pool:0 (1)
    //  12: SUB_I32
    //  13: STORE_VAR_I32 var:1
    //  16: JMP -19 -> 0
    //  19: RET_VOID
    assert_eq!(bc[3], 0x80, "JMP_IF_NOT");
    assert_eq!(i16::from_le_bytes([bc[4], bc[5]]), 13, "forward LE i16");
    assert_eq!(bc[16], 0x7C, "JMP");
    assert_eq!(i16::from_le_bytes([bc[17], bc[18]]), -19, "backward LE i16");
}

#[test]
fn wire_when_seven_byte_copy_region_then_three_le_u16_operands() {
    // COPY_REGION emits opcode + LE u16 dst_var + LE u16 dst_desc + LE u16
    // src_desc. It is the only 7-byte shape.
    let bc = bytecode_of(
        "
PROGRAM main
  VAR
    x : ARRAY[1..2] OF DINT;
    y : ARRAY[1..2] OF DINT;
  END_VAR
  x := y;
END_PROGRAM
",
    );
    assert_eq!(opcode::instruction_size(opcode::COPY_REGION), 7);
    let pos = bc
        .iter()
        .position(|&b| b == opcode::COPY_REGION)
        .expect("whole-array assignment emits COPY_REGION");
    assert!(
        pos + 7 <= bc.len(),
        "COPY_REGION has 6 trailing operand bytes"
    );

    // x is var 0 and y is var 1. Both arrays are ARRAY[1..2] OF DINT, so
    // `add_array_descriptor` dedupes them onto one descriptor index.
    assert_eq!(
        u16::from_le_bytes([bc[pos + 1], bc[pos + 2]]),
        0,
        "dst_var is x"
    );
    let dst_desc = u16::from_le_bytes([bc[pos + 3], bc[pos + 4]]);
    let src_desc = u16::from_le_bytes([bc[pos + 5], bc[pos + 6]]);
    assert_eq!(dst_desc, src_desc, "identical types share a descriptor");

    // The source offset is delivered by a preceding LOAD_VAR_I32 of y.
    assert_eq!(bc[pos - 3], opcode::LOAD_VAR_I32);
    assert_eq!(
        u16::from_le_bytes([bc[pos - 2], bc[pos - 1]]),
        1,
        "src is y"
    );
}

#[test]
fn wire_when_five_byte_call_then_two_le_u16_operands() {
    // CALL emits opcode + LE u16 func_id + LE u16 var_offset.
    // The CALL appears in the program function (the caller), whose
    // FunctionId varies depending on how many functions are declared.
    let container = parse_and_compile(
        "
FUNCTION ADD_ONE : DINT
VAR_INPUT
    x : DINT;
END_VAR
    ADD_ONE := x + 1;
END_FUNCTION

PROGRAM main
VAR
    r : DINT;
END_VAR
    r := ADD_ONE(5);
END_PROGRAM
",
        &CompilerOptions::default(),
    );
    // Walk every function looking for CALL. Any function may contain
    // it; we just need one occurrence to validate the wire shape.
    let (call_bc, call_pos) = container
        .code
        .functions
        .iter()
        .find_map(|entry| {
            let bc = container.code.get_function_bytecode(entry.function_id)?;
            bc.iter().position(|&b| b == opcode::CALL).map(|p| (bc, p))
        })
        .unwrap();
    assert_eq!(opcode::instruction_size(opcode::CALL), 5);
    assert!(
        call_pos + 5 <= call_bc.len(),
        "CALL has 4 trailing operand bytes"
    );
    // Decode trailing operands: two LE u16 values. We don't assert
    // exact values (codegen may renumber functions/vars) but they
    // must decode without panic.
    let _func_id = u16::from_le_bytes([call_bc[call_pos + 1], call_bc[call_pos + 2]]);
    let _var_offset = u16::from_le_bytes([call_bc[call_pos + 3], call_bc[call_pos + 4]]);
}

#[test]
fn wire_when_eight_byte_str_init_then_u32_plus_u16_plus_u8_operands() {
    // STR_INIT is an 8-byte shape (op + u32 data_offset + u16 max_len + u8
    // char_width). It appears in the program-init function (FunctionId 0),
    // not main.
    let container = parse_and_compile(
        "
PROGRAM main
  VAR
    s : STRING[10];
  END_VAR
END_PROGRAM
",
        &CompilerOptions::default(),
    );
    let init_bc = container
        .code
        .get_function_bytecode(ironplc_container::FunctionId::new(0))
        .unwrap();
    // Find STR_INIT (0xB8). Validate the 7 trailing operand bytes
    // decode as LE u32 + LE u16 + u8.
    let pos = init_bc.iter().position(|&b| b == 0xB8).unwrap();
    assert_eq!(opcode::instruction_size(opcode::STR_INIT), 8);
    assert!(
        pos + 8 <= init_bc.len(),
        "STR_INIT has 7 trailing operand bytes"
    );
    let _data_offset = u32::from_le_bytes([
        init_bc[pos + 1],
        init_bc[pos + 2],
        init_bc[pos + 3],
        init_bc[pos + 4],
    ]);
    let max_len = u16::from_le_bytes([init_bc[pos + 5], init_bc[pos + 6]]);
    assert_eq!(max_len, 10, "STRING[10] declares max_len = 10");
    assert_eq!(
        init_bc[pos + 7],
        1,
        "STRING declares char_width = 1 (narrow)"
    );
}

#[test]
fn wire_when_five_byte_len_str_then_le_u32_operand() {
    // LEN_STR is a 5-byte shape (op + u32 data_offset).
    let bc = bytecode_of(
        "
PROGRAM main
  VAR
    s : STRING[10];
    n : DINT;
  END_VAR
  n := LEN(s);
END_PROGRAM
",
    );
    let pos = bc.iter().position(|&b| b == 0xC4).unwrap();
    assert_eq!(opcode::instruction_size(opcode::LEN_STR), 5);
    assert!(pos + 5 <= bc.len(), "LEN_STR has 4 trailing u32 bytes");
    let _data_offset = u32::from_le_bytes([bc[pos + 1], bc[pos + 2], bc[pos + 3], bc[pos + 4]]);
}

#[test]
fn wire_when_nine_byte_find_str_then_two_le_u32_operands() {
    // FIND_STR / REPLACE_STR / INSERT_STR / CONCAT_STR are 9-byte
    // shapes: opcode + two LE u32 data_offsets.
    let bc = bytecode_of(
        "
PROGRAM main
  VAR
    s1 : STRING[10];
    s2 : STRING[5];
    n : DINT;
  END_VAR
  n := FIND(s1, s2);
END_PROGRAM
",
    );
    let pos = bc.iter().position(|&b| b == 0xC8).unwrap();
    assert_eq!(opcode::instruction_size(opcode::FIND_STR), 9);
    assert!(pos + 9 <= bc.len(), "FIND_STR has 8 trailing u32 bytes");
    let _in1 = u32::from_le_bytes([bc[pos + 1], bc[pos + 2], bc[pos + 3], bc[pos + 4]]);
    let _in2 = u32::from_le_bytes([bc[pos + 5], bc[pos + 6], bc[pos + 7], bc[pos + 8]]);
}

#[test]
fn wire_when_ret_void_then_one_byte_ends_program() {
    // Every program ends with RET_VOID (0x8C). Trivial guard, but it
    // pins a wire-level invariant: programs are byte-terminated.
    let bc = bytecode_of(
        "
PROGRAM main
  VAR
    x : DINT;
  END_VAR
  x := 0;
END_PROGRAM
",
    );
    assert_eq!(
        bc.last().copied(),
        Some(0x8C),
        "RET_VOID terminates program"
    );
}

// ---------------------------------------------------------------------------
// Completeness guard.
//
// The per-family tests above pin the byte value of every opcode by name. This
// test proves that set is *complete*: it compares the pinned registry below to
// the set of assigned opcodes reported by `opcode::is_assigned` (which is
// derived from `instruction_size`, the match every new opcode must update).
// Adding, removing, or renumbering an opcode without editing this file fails
// this test with a clear diff -- so no opcode can change or be introduced
// without a deliberate, reviewed change to the wire-format guard.
// ---------------------------------------------------------------------------

#[test]
fn opcode_pins_when_compared_to_assigned_set_then_complete() {
    // Every opcode byte pinned by the family tests above. Keep in sync with
    // `instruction_size` in `container/src/opcode.rs`.
    let pinned: &[u8] = &[
        opcode::ADD_I32,
        opcode::SUB_I32,
        opcode::MUL_I32,
        opcode::DIV_I32,
        opcode::MOD_I32,
        opcode::NEG_I32,
        opcode::ADD_I64,
        opcode::SUB_I64,
        opcode::MUL_I64,
        opcode::DIV_I64,
        opcode::MOD_I64,
        opcode::NEG_I64,
        opcode::DIV_U32,
        opcode::MOD_U32,
        opcode::DIV_U64,
        opcode::MOD_U64,
        opcode::ADD_F32,
        opcode::SUB_F32,
        opcode::MUL_F32,
        opcode::DIV_F32,
        opcode::NEG_F32,
        opcode::ADD_F64,
        opcode::SUB_F64,
        opcode::MUL_F64,
        opcode::DIV_F64,
        opcode::NEG_F64,
        opcode::EQ_I32,
        opcode::NE_I32,
        opcode::LT_I32,
        opcode::LE_I32,
        opcode::GT_I32,
        opcode::GE_I32,
        opcode::EQ_I64,
        opcode::NE_I64,
        opcode::LT_I64,
        opcode::LE_I64,
        opcode::GT_I64,
        opcode::GE_I64,
        opcode::LT_U32,
        opcode::LE_U32,
        opcode::GT_U32,
        opcode::GE_U32,
        opcode::LT_U64,
        opcode::LE_U64,
        opcode::GT_U64,
        opcode::GE_U64,
        opcode::EQ_F32,
        opcode::NE_F32,
        opcode::LT_F32,
        opcode::LE_F32,
        opcode::GT_F32,
        opcode::GE_F32,
        opcode::EQ_F64,
        opcode::NE_F64,
        opcode::LT_F64,
        opcode::LE_F64,
        opcode::GT_F64,
        opcode::GE_F64,
        opcode::BOOL_AND,
        opcode::BOOL_OR,
        opcode::BOOL_XOR,
        opcode::BOOL_NOT,
        opcode::BIT_AND_32,
        opcode::BIT_OR_32,
        opcode::BIT_XOR_32,
        opcode::BIT_NOT_32,
        opcode::BIT_AND_64,
        opcode::BIT_OR_64,
        opcode::BIT_XOR_64,
        opcode::BIT_NOT_64,
        opcode::TRUNC_I8,
        opcode::TRUNC_U8,
        opcode::TRUNC_I16,
        opcode::TRUNC_U16,
        opcode::LOAD_INDIRECT,
        opcode::STORE_INDIRECT,
        opcode::LOAD_TRUE,
        opcode::LOAD_FALSE,
        opcode::POP,
        opcode::DUP,
        opcode::SWAP,
        opcode::RET,
        opcode::RET_VOID,
        opcode::FB_STORE_PARAM,
        opcode::FB_LOAD_PARAM,
        opcode::LOAD_CONST_I32,
        opcode::LOAD_CONST_I64,
        opcode::LOAD_CONST_F32,
        opcode::LOAD_CONST_F64,
        opcode::LOAD_CONST_STR,
        opcode::LOAD_VAR_I32,
        opcode::LOAD_VAR_I64,
        opcode::LOAD_VAR_F32,
        opcode::LOAD_VAR_F64,
        opcode::STORE_VAR_I32,
        opcode::STORE_VAR_I64,
        opcode::STORE_VAR_F32,
        opcode::STORE_VAR_F64,
        opcode::FB_LOAD_INSTANCE,
        opcode::FB_CALL,
        opcode::JMP,
        opcode::JMP_IF_NOT,
        opcode::BUILTIN,
        opcode::CALL,
        opcode::LOAD_ARRAY,
        opcode::REF_ELEM,
        opcode::STORE_ARRAY,
        opcode::LOAD_ARRAY_DEREF,
        opcode::STORE_ARRAY_DEREF,
        opcode::STR_INIT_ARRAY,
        opcode::STR_LOAD_ARRAY_ELEM,
        opcode::STR_STORE_ARRAY_ELEM,
        opcode::STR_LOAD_ARRAY_DEREF,
        opcode::STR_STORE_ARRAY_DEREF,
        opcode::STR_LOAD_VAR,
        opcode::STR_STORE_VAR,
        opcode::LEN_STR,
        opcode::DELETE_STR,
        opcode::LEFT_STR,
        opcode::RIGHT_STR,
        opcode::MID_STR,
        opcode::STR_INIT,
        opcode::CMP_BR_I32,
        opcode::CMP_BR_I64,
        opcode::COPY_REGION,
        opcode::COPY_REGION_DEREF,
        opcode::FIND_STR,
        opcode::REPLACE_STR,
        opcode::INSERT_STR,
        opcode::CONCAT_STR,
        opcode::METHOD_CALL,
    ];

    let mut pinned_sorted = pinned.to_vec();
    pinned_sorted.sort_unstable();
    let mut deduped = pinned_sorted.clone();
    deduped.dedup();
    assert_eq!(
        pinned_sorted, deduped,
        "two opcodes share a byte value in the pinned registry"
    );

    let assigned: Vec<u8> = (0u8..=255).filter(|&b| opcode::is_assigned(b)).collect();
    assert_eq!(
        pinned_sorted, assigned,
        "pinned opcode registry != assigned opcode set: an opcode was added, \
         removed, or renumbered without updating wire_format.rs"
    );
}
