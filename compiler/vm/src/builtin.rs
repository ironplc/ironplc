//! Built-in standard library function dispatch.
//!
//! Handles execution of the BUILTIN opcode by dispatching on the function ID.

use ironplc_container::opcode;
use ironplc_container::FunctionId;

use crate::error::Trap;
use crate::stack::OperandStack;
use ironplc_container::Slot;

/// Dispatches a built-in function call by `func_id`.
///
/// Pops arguments from and pushes results onto the operand stack.
/// Returns `Err(Trap)` for invalid function IDs or runtime errors
/// (e.g. negative exponent).
#[inline]
pub fn dispatch(func_id: u16, stack: &mut OperandStack) -> Result<(), Trap> {
    match func_id {
        opcode::builtin::EXPT_I32 => {
            let b = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32();
            if b < 0 {
                return Err(Trap::NegativeExponent);
            }
            stack.push(Slot::from_i32(a.wrapping_pow(b as u32)))?;
            Ok(())
        }
        opcode::builtin::EXPT_F32 => {
            let b = stack.pop()?.as_f32();
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.powf(b)))?;
            Ok(())
        }
        opcode::builtin::EXPT_F64 => {
            let b = stack.pop()?.as_f64();
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.powf(b)))?;
            Ok(())
        }
        opcode::builtin::ABS_I32 => {
            let a = stack.pop()?.as_i32();
            stack.push(Slot::from_i32(a.wrapping_abs()))?;
            Ok(())
        }
        opcode::builtin::MIN_I32 => {
            let b = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32();
            stack.push(Slot::from_i32(a.min(b)))?;
            Ok(())
        }
        opcode::builtin::MAX_I32 => {
            let b = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32();
            stack.push(Slot::from_i32(a.max(b)))?;
            Ok(())
        }
        opcode::builtin::LIMIT_I32 => {
            let mx = stack.pop()?.as_i32();
            let in_val = stack.pop()?.as_i32();
            let mn = stack.pop()?.as_i32();
            stack.push(Slot::from_i32(limit(in_val, mn, mx)))?;
            Ok(())
        }
        opcode::builtin::SEL_I32 => {
            let in1 = stack.pop()?.as_i32();
            let in0 = stack.pop()?.as_i32();
            let g = stack.pop()?.as_i32();
            stack.push(Slot::from_i32(if g == 0 { in0 } else { in1 }))?;
            Ok(())
        }
        opcode::builtin::SHL_I32 => {
            let n = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32();
            stack.push(Slot::from_i32(a.wrapping_shl(n as u32)))?;
            Ok(())
        }
        opcode::builtin::SHL_I64 => {
            let n = stack.pop()?.as_i64();
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_i64(a.wrapping_shl(n as u32)))?;
            Ok(())
        }
        opcode::builtin::SHR_I32 => {
            let n = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32();
            // Logical shift right: treat as unsigned to fill with zeros.
            stack.push(Slot::from_i32(((a as u32).wrapping_shr(n as u32)) as i32))?;
            Ok(())
        }
        opcode::builtin::SHR_I64 => {
            let n = stack.pop()?.as_i64();
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_i64(((a as u64).wrapping_shr(n as u32)) as i64))?;
            Ok(())
        }
        opcode::builtin::ROL_I32 => {
            let n = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32();
            stack.push(Slot::from_i32((a as u32).rotate_left(n as u32) as i32))?;
            Ok(())
        }
        opcode::builtin::ROL_I64 => {
            let n = stack.pop()?.as_i64();
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_i64((a as u64).rotate_left(n as u32) as i64))?;
            Ok(())
        }
        opcode::builtin::ROR_I32 => {
            let n = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32();
            stack.push(Slot::from_i32((a as u32).rotate_right(n as u32) as i32))?;
            Ok(())
        }
        opcode::builtin::ROR_I64 => {
            let n = stack.pop()?.as_i64();
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_i64((a as u64).rotate_right(n as u32) as i64))?;
            Ok(())
        }
        opcode::builtin::ROL_U8 => {
            let n = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32() as u8;
            stack.push(Slot::from_i32(a.rotate_left(n as u32) as i32))?;
            Ok(())
        }
        opcode::builtin::ROL_U16 => {
            let n = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32() as u16;
            stack.push(Slot::from_i32(a.rotate_left(n as u32) as i32))?;
            Ok(())
        }
        opcode::builtin::ROR_U8 => {
            let n = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32() as u8;
            stack.push(Slot::from_i32(a.rotate_right(n as u32) as i32))?;
            Ok(())
        }
        opcode::builtin::ROR_U16 => {
            let n = stack.pop()?.as_i32();
            let a = stack.pop()?.as_i32() as u16;
            stack.push(Slot::from_i32(a.rotate_right(n as u32) as i32))?;
            Ok(())
        }
        opcode::builtin::ABS_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.abs()))?;
            Ok(())
        }
        opcode::builtin::ABS_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.abs()))?;
            Ok(())
        }
        opcode::builtin::MIN_F32 => {
            let b = stack.pop()?.as_f32();
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.min(b)))?;
            Ok(())
        }
        opcode::builtin::MIN_F64 => {
            let b = stack.pop()?.as_f64();
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.min(b)))?;
            Ok(())
        }
        opcode::builtin::MAX_F32 => {
            let b = stack.pop()?.as_f32();
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.max(b)))?;
            Ok(())
        }
        opcode::builtin::MAX_F64 => {
            let b = stack.pop()?.as_f64();
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.max(b)))?;
            Ok(())
        }
        opcode::builtin::LIMIT_F32 => {
            let mx = stack.pop()?.as_f32();
            let in_val = stack.pop()?.as_f32();
            let mn = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(float_clamp_f32(in_val, mn, mx)))?;
            Ok(())
        }
        opcode::builtin::LIMIT_F64 => {
            let mx = stack.pop()?.as_f64();
            let in_val = stack.pop()?.as_f64();
            let mn = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(float_clamp_f64(in_val, mn, mx)))?;
            Ok(())
        }
        opcode::builtin::SEL_F32 => {
            let in1 = stack.pop()?.as_f32();
            let in0 = stack.pop()?.as_f32();
            let g = stack.pop()?.as_i32();
            stack.push(Slot::from_f32(if g == 0 { in0 } else { in1 }))?;
            Ok(())
        }
        opcode::builtin::SEL_F64 => {
            let in1 = stack.pop()?.as_f64();
            let in0 = stack.pop()?.as_f64();
            let g = stack.pop()?.as_i32();
            stack.push(Slot::from_f64(if g == 0 { in0 } else { in1 }))?;
            Ok(())
        }
        opcode::builtin::SQRT_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.sqrt()))?;
            Ok(())
        }
        opcode::builtin::SQRT_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.sqrt()))?;
            Ok(())
        }
        opcode::builtin::LN_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.ln()))?;
            Ok(())
        }
        opcode::builtin::LN_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.ln()))?;
            Ok(())
        }
        opcode::builtin::LOG_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.log10()))?;
            Ok(())
        }
        opcode::builtin::LOG_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.log10()))?;
            Ok(())
        }
        opcode::builtin::EXP_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.exp()))?;
            Ok(())
        }
        opcode::builtin::EXP_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.exp()))?;
            Ok(())
        }
        opcode::builtin::SIN_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.sin()))?;
            Ok(())
        }
        opcode::builtin::SIN_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.sin()))?;
            Ok(())
        }
        opcode::builtin::COS_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.cos()))?;
            Ok(())
        }
        opcode::builtin::COS_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.cos()))?;
            Ok(())
        }
        opcode::builtin::TAN_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.tan()))?;
            Ok(())
        }
        opcode::builtin::TAN_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.tan()))?;
            Ok(())
        }
        opcode::builtin::ASIN_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.asin()))?;
            Ok(())
        }
        opcode::builtin::ASIN_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.asin()))?;
            Ok(())
        }
        opcode::builtin::ACOS_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.acos()))?;
            Ok(())
        }
        opcode::builtin::ACOS_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.acos()))?;
            Ok(())
        }
        opcode::builtin::ATAN_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.atan()))?;
            Ok(())
        }
        opcode::builtin::ATAN_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.atan()))?;
            Ok(())
        }
        opcode::builtin::ATAN2_F32 => {
            let b = stack.pop()?.as_f32();
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.atan2(b)))?;
            Ok(())
        }
        opcode::builtin::ATAN2_F64 => {
            let b = stack.pop()?.as_f64();
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.atan2(b)))?;
            Ok(())
        }
        opcode::builtin::TRUNC_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.trunc()))?;
            Ok(())
        }
        opcode::builtin::MOD_F64 => {
            // IEEE-754 remainder with the sign of the dividend (fmod).
            // a % 0.0 is NaN, not a trap.
            let b = stack.pop()?.as_f64();
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a % b))?;
            Ok(())
        }
        opcode::builtin::TRUNC_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.trunc()))?;
            Ok(())
        }
        opcode::builtin::ROUND_EVEN_F32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a.round_ties_even()))?;
            Ok(())
        }
        opcode::builtin::ROUND_EVEN_F64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f64(a.round_ties_even()))?;
            Ok(())
        }
        opcode::builtin::MOD_F32 => {
            // IEEE-754 remainder with the sign of the dividend (fmod).
            // a % 0.0 is NaN, not a trap.
            let b = stack.pop()?.as_f32();
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f32(a % b))?;
            Ok(())
        }
        opcode::builtin::EXPT_U32 => {
            let b = stack.pop()?.as_i32() as u32;
            let a = stack.pop()?.as_i32() as u32;
            stack.push(Slot::from_i32(a.wrapping_pow(b) as i32))?;
            Ok(())
        }
        opcode::builtin::EXPT_U64 => {
            // Two's complement multiplication wraps to the same bits signed
            // or unsigned, so only the exponent is read differently.
            let b = stack.pop()?.as_i64() as u64;
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_i64(wrapping_pow_i64(a, b)))?;
            Ok(())
        }
        opcode::builtin::EXPT_I64 => {
            let b = stack.pop()?.as_i64();
            let a = stack.pop()?.as_i64();
            if b < 0 {
                return Err(Trap::NegativeExponent);
            }
            stack.push(Slot::from_i64(wrapping_pow_i64(a, b as u64)))?;
            Ok(())
        }
        opcode::builtin::ABS_I64 => {
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_i64(a.wrapping_abs()))?;
            Ok(())
        }
        opcode::builtin::MIN_I64 => {
            let b = stack.pop()?.as_i64();
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_i64(a.min(b)))?;
            Ok(())
        }
        opcode::builtin::MAX_I64 => {
            let b = stack.pop()?.as_i64();
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_i64(a.max(b)))?;
            Ok(())
        }
        opcode::builtin::LIMIT_I64 => {
            let mx = stack.pop()?.as_i64();
            let in_val = stack.pop()?.as_i64();
            let mn = stack.pop()?.as_i64();
            stack.push(Slot::from_i64(limit(in_val, mn, mx)))?;
            Ok(())
        }
        opcode::builtin::SEL_I64 => {
            let in1 = stack.pop()?.as_i64();
            let in0 = stack.pop()?.as_i64();
            let g = stack.pop()?.as_i32();
            stack.push(Slot::from_i64(if g == 0 { in0 } else { in1 }))?;
            Ok(())
        }
        opcode::builtin::MIN_U32 => {
            let b = stack.pop()?.as_i32() as u32;
            let a = stack.pop()?.as_i32() as u32;
            stack.push(Slot::from_i32(a.min(b) as i32))?;
            Ok(())
        }
        opcode::builtin::MAX_U32 => {
            let b = stack.pop()?.as_i32() as u32;
            let a = stack.pop()?.as_i32() as u32;
            stack.push(Slot::from_i32(a.max(b) as i32))?;
            Ok(())
        }
        opcode::builtin::LIMIT_U32 => {
            let mx = stack.pop()?.as_i32() as u32;
            let in_val = stack.pop()?.as_i32() as u32;
            let mn = stack.pop()?.as_i32() as u32;
            stack.push(Slot::from_i32(limit(in_val, mn, mx) as i32))?;
            Ok(())
        }
        opcode::builtin::MIN_U64 => {
            let b = stack.pop()?.as_i64() as u64;
            let a = stack.pop()?.as_i64() as u64;
            stack.push(Slot::from_i64(a.min(b) as i64))?;
            Ok(())
        }
        opcode::builtin::MAX_U64 => {
            let b = stack.pop()?.as_i64() as u64;
            let a = stack.pop()?.as_i64() as u64;
            stack.push(Slot::from_i64(a.max(b) as i64))?;
            Ok(())
        }
        opcode::builtin::LIMIT_U64 => {
            let mx = stack.pop()?.as_i64() as u64;
            let in_val = stack.pop()?.as_i64() as u64;
            let mn = stack.pop()?.as_i64() as u64;
            stack.push(Slot::from_i64(limit(in_val, mn, mx) as i64))?;
            Ok(())
        }
        // --- Type conversion opcodes ---
        opcode::builtin::CONV_I32_TO_F32 => {
            let a = stack.pop()?.as_i32();
            stack.push(Slot::from_f32(a as f32))?;
            Ok(())
        }
        opcode::builtin::CONV_I32_TO_F64 => {
            let a = stack.pop()?.as_i32();
            stack.push(Slot::from_f64(a as f64))?;
            Ok(())
        }
        opcode::builtin::CONV_I64_TO_F32 => {
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_f32(a as f32))?;
            Ok(())
        }
        opcode::builtin::CONV_I64_TO_F64 => {
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_f64(a as f64))?;
            Ok(())
        }
        opcode::builtin::CONV_U32_TO_F32 => {
            let a = stack.pop()?.as_i32() as u32;
            stack.push(Slot::from_f32(a as f32))?;
            Ok(())
        }
        opcode::builtin::CONV_U32_TO_F64 => {
            let a = stack.pop()?.as_i32() as u32;
            stack.push(Slot::from_f64(a as f64))?;
            Ok(())
        }
        opcode::builtin::CONV_U64_TO_F32 => {
            let a = stack.pop()?.as_i64() as u64;
            stack.push(Slot::from_f32(a as f32))?;
            Ok(())
        }
        opcode::builtin::CONV_U64_TO_F64 => {
            let a = stack.pop()?.as_i64() as u64;
            stack.push(Slot::from_f64(a as f64))?;
            Ok(())
        }
        opcode::builtin::CONV_F32_TO_I32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_i32(a as i32))?;
            Ok(())
        }
        opcode::builtin::CONV_F32_TO_I64 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_i64(a as i64))?;
            Ok(())
        }
        opcode::builtin::CONV_F64_TO_I32 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_i32(a as i32))?;
            Ok(())
        }
        opcode::builtin::CONV_F64_TO_I64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_i64(a as i64))?;
            Ok(())
        }
        opcode::builtin::CONV_F32_TO_U32 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_i32(a as u32 as i32))?;
            Ok(())
        }
        opcode::builtin::CONV_F32_TO_U64 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_i64(a as u64 as i64))?;
            Ok(())
        }
        opcode::builtin::CONV_F64_TO_U32 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_i32(a as u32 as i32))?;
            Ok(())
        }
        opcode::builtin::CONV_F64_TO_U64 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_i64(a as u64 as i64))?;
            Ok(())
        }
        opcode::builtin::CONV_F32_TO_F64 => {
            let a = stack.pop()?.as_f32();
            stack.push(Slot::from_f64(a as f64))?;
            Ok(())
        }
        opcode::builtin::CONV_F64_TO_F32 => {
            let a = stack.pop()?.as_f64();
            stack.push(Slot::from_f32(a as f32))?;
            Ok(())
        }
        opcode::builtin::CHECK_SUBSCRIPT_I64 => {
            let value = stack.pop()?.as_i64();
            push_subscript(stack, value.into())
        }
        opcode::builtin::CHECK_SUBSCRIPT_U64 => {
            let value = stack.pop()?.as_i64() as u64;
            push_subscript(stack, value.into())
        }
        opcode::builtin::CHECK_SUBSCRIPT_U32 => {
            let value = stack.pop()?.as_i32() as u32;
            push_subscript(stack, value.into())
        }
        opcode::builtin::CONV_U32_TO_I64 => {
            let a = stack.pop()?.as_i32() as u32;
            stack.push(Slot::from_i64(a as u64 as i64))?;
            Ok(())
        }
        // --- Integer to boolean conversion opcodes ---
        opcode::builtin::CONV_I32_TO_BOOL => {
            let a = stack.pop()?.as_i32();
            stack.push(Slot::from_i32(if a != 0 { 1 } else { 0 }))?;
            Ok(())
        }
        opcode::builtin::CONV_I64_TO_BOOL => {
            let a = stack.pop()?.as_i64();
            stack.push(Slot::from_i32(if a != 0 { 1 } else { 0 }))?;
            Ok(())
        }
        // --- BCD conversion opcodes ---
        opcode::builtin::BCD_TO_INT_8 => {
            let a = stack.pop()?.as_i32() as u8;
            stack.push(Slot::from_i32(bcd_to_int_u8(a) as i32))?;
            Ok(())
        }
        opcode::builtin::BCD_TO_INT_16 => {
            let a = stack.pop()?.as_i32() as u16;
            stack.push(Slot::from_i32(bcd_to_int_u16(a) as i32))?;
            Ok(())
        }
        opcode::builtin::BCD_TO_INT_32 => {
            let a = stack.pop()?.as_i32() as u32;
            stack.push(Slot::from_i32(bcd_to_int_u32(a) as i32))?;
            Ok(())
        }
        opcode::builtin::BCD_TO_INT_64 => {
            let a = stack.pop()?.as_i64() as u64;
            stack.push(Slot::from_i64(bcd_to_int_u64(a) as i64))?;
            Ok(())
        }
        opcode::builtin::INT_TO_BCD_8 => {
            let a = stack.pop()?.as_i32() as u8;
            stack.push(Slot::from_i32(int_to_bcd_u8(a) as i32))?;
            Ok(())
        }
        opcode::builtin::INT_TO_BCD_16 => {
            let a = stack.pop()?.as_i32() as u16;
            stack.push(Slot::from_i32(int_to_bcd_u16(a) as i32))?;
            Ok(())
        }
        opcode::builtin::INT_TO_BCD_32 => {
            let a = stack.pop()?.as_i32() as u32;
            stack.push(Slot::from_i32(int_to_bcd_u32(a) as i32))?;
            Ok(())
        }
        opcode::builtin::INT_TO_BCD_64 => {
            let a = stack.pop()?.as_i64() as u64;
            stack.push(Slot::from_i64(int_to_bcd_u64(a) as i64))?;
            Ok(())
        }
        // MUX (multiplexer) for all type widths. Its IDs are a range per
        // type, so they cannot be match arms: `mux_info` recognises them.
        id => match opcode::builtin::mux_info(id) {
            Some(n) if id >= opcode::builtin::MUX_F64_BASE => dispatch_mux_f64(n as usize, stack),
            Some(n) if id >= opcode::builtin::MUX_F32_BASE => dispatch_mux_f32(n as usize, stack),
            Some(n) if id >= opcode::builtin::MUX_I64_BASE => dispatch_mux_i64(n as usize, stack),
            Some(n) => dispatch_mux_i32(n as usize, stack),
            None => Err(Trap::InvalidBuiltinFunction(FunctionId::new(func_id))),
        },
    }
}

/// Dispatches MUX for 32-bit integer values.
///
/// Stack layout (top to bottom): IN(n-1), ..., IN1, IN0, K
/// Pops all n IN values and K, pushes IN[K] (clamped to 0..n-1).
fn dispatch_mux_i32(n: usize, stack: &mut OperandStack) -> Result<(), Trap> {
    // Stack layout (top down): IN(n-1), ..., IN0, K. Select in place to
    // avoid heap allocation for the input buffer.
    let k = stack.peek_at(n)?.as_i32();
    let idx = (k.max(0) as usize).min(n - 1);
    let selected = stack.peek_at(n - 1 - idx)?.as_i32();
    stack.truncate_by(n + 1)?;
    stack.push(Slot::from_i32(selected))?;
    Ok(())
}

/// Dispatches MUX for 64-bit integer values.
fn dispatch_mux_i64(n: usize, stack: &mut OperandStack) -> Result<(), Trap> {
    let k = stack.peek_at(n)?.as_i32(); // K is always i32
    let idx = (k.max(0) as usize).min(n - 1);
    let selected = stack.peek_at(n - 1 - idx)?.as_i64();
    stack.truncate_by(n + 1)?;
    stack.push(Slot::from_i64(selected))?;
    Ok(())
}

/// Dispatches MUX for 32-bit float values.
fn dispatch_mux_f32(n: usize, stack: &mut OperandStack) -> Result<(), Trap> {
    let k = stack.peek_at(n)?.as_i32(); // K is always i32
    let idx = (k.max(0) as usize).min(n - 1);
    let selected = stack.peek_at(n - 1 - idx)?.as_f32();
    stack.truncate_by(n + 1)?;
    stack.push(Slot::from_f32(selected))?;
    Ok(())
}

/// Dispatches MUX for 64-bit float values.
fn dispatch_mux_f64(n: usize, stack: &mut OperandStack) -> Result<(), Trap> {
    let k = stack.peek_at(n)?.as_i32(); // K is always i32
    let idx = (k.max(0) as usize).min(n - 1);
    let selected = stack.peek_at(n - 1 - idx)?.as_f64();
    stack.truncate_by(n + 1)?;
    stack.push(Slot::from_f64(selected))?;
    Ok(())
}

/// `LIMIT` as IEC 61131-3 defines it, `MIN(MAX(IN, MN), MX)`. Unlike
/// `Ord::clamp`, it does not panic when `MN > MX`; the result is then `MX`.
/// Pushes the array subscript `value` as a `DINT`, or traps when it is
/// outside the range of `DINT`.
fn push_subscript(stack: &mut OperandStack, value: i128) -> Result<(), Trap> {
    let subscript = i32::try_from(value).map_err(|_| Trap::SubscriptOutOfRange { value })?;
    stack.push(Slot::from_i32(subscript))?;
    Ok(())
}

fn limit<T: Ord>(val: T, mn: T, mx: T) -> T {
    val.max(mn).min(mx)
}

/// `base` raised to `exp`, wrapping on overflow, for any 64-bit exponent.
/// `i64::wrapping_pow` takes a `u32` exponent, so a larger one would have to
/// be truncated first.
fn wrapping_pow_i64(base: i64, exp: u64) -> i64 {
    let mut result: i64 = 1;
    let mut base = base;
    let mut exp = exp;
    while exp > 0 {
        if exp & 1 == 1 {
            result = result.wrapping_mul(base);
        }
        base = base.wrapping_mul(base);
        exp >>= 1;
    }
    result
}

/// IEEE 754-safe clamp for f32. Unlike `f32::clamp`, this does not panic
/// when `mn`, `mx`, or `val` is NaN. NaN propagates: if any input is NaN
/// the result is NaN.
#[inline]
fn float_clamp_f32(val: f32, mn: f32, mx: f32) -> f32 {
    if val.is_nan() || mn.is_nan() || mx.is_nan() {
        return f32::NAN;
    }
    // MIN(MAX(IN, MN), MX), as for the integer handlers.
    let at_least_mn = if val < mn { mn } else { val };
    if at_least_mn > mx {
        mx
    } else {
        at_least_mn
    }
}

// =============================================================================
// BCD conversion helpers
// =============================================================================

/// Decodes a BCD-encoded u8 (2 digits, max 99) to its integer value.
/// Invalid BCD nibbles (>9) are treated as 0.
#[inline]
fn bcd_to_int_u8(bcd: u8) -> u8 {
    let d1 = (bcd >> 4) & 0x0F;
    let d0 = bcd & 0x0F;
    let d1 = if d1 > 9 { 0 } else { d1 };
    let d0 = if d0 > 9 { 0 } else { d0 };
    d1 * 10 + d0
}

/// Decodes a BCD-encoded u16 (4 digits, max 9999) to its integer value.
#[inline]
fn bcd_to_int_u16(bcd: u16) -> u16 {
    let mut result: u16 = 0;
    let mut shift = 12;
    let mut multiplier: u16 = 1000;
    for _ in 0..3 {
        let nibble = (bcd >> shift) & 0x0F;
        let nibble = if nibble > 9 { 0 } else { nibble };
        result += nibble * multiplier;
        shift -= 4;
        multiplier /= 10;
    }
    let nibble = bcd & 0x0F;
    let nibble = if nibble > 9 { 0 } else { nibble };
    result + nibble
}

/// Decodes a BCD-encoded u32 (8 digits, max 99_999_999) to its integer value.
#[inline]
fn bcd_to_int_u32(bcd: u32) -> u32 {
    let mut result: u32 = 0;
    for i in 0..8 {
        let nibble = (bcd >> (4 * (7 - i))) & 0x0F;
        let nibble = if nibble > 9 { 0 } else { nibble };
        result = result * 10 + nibble;
    }
    result
}

/// Decodes a BCD-encoded u64 (16 digits) to its integer value.
#[inline]
fn bcd_to_int_u64(bcd: u64) -> u64 {
    let mut result: u64 = 0;
    for i in 0..16 {
        let nibble = (bcd >> (4 * (15 - i))) & 0x0F;
        let nibble = if nibble > 9 { 0 } else { nibble };
        result = result * 10 + nibble;
    }
    result
}

/// Encodes a u8 value (max 99) as BCD. Values > 99 wrap.
#[inline]
fn int_to_bcd_u8(val: u8) -> u8 {
    let val = val % 100;
    ((val / 10) << 4) | (val % 10)
}

/// Encodes a u16 value (max 9999) as BCD. Values > 9999 wrap.
#[inline]
fn int_to_bcd_u16(val: u16) -> u16 {
    let val = val % 10000;
    let mut result: u16 = 0;
    let mut remaining = val;
    for i in 0..4 {
        let digit = remaining % 10;
        result |= digit << (4 * i);
        remaining /= 10;
    }
    result
}

/// Encodes a u32 value (max 99_999_999) as BCD. Values > 99_999_999 wrap.
#[inline]
fn int_to_bcd_u32(val: u32) -> u32 {
    let val = val % 100_000_000;
    let mut result: u32 = 0;
    let mut remaining = val;
    for i in 0..8 {
        let digit = remaining % 10;
        result |= digit << (4 * i);
        remaining /= 10;
    }
    result
}

/// Encodes a u64 value as BCD (16 digits).
#[inline]
fn int_to_bcd_u64(val: u64) -> u64 {
    let val = val % 10_000_000_000_000_000;
    let mut result: u64 = 0;
    let mut remaining = val;
    for i in 0..16 {
        let digit = remaining % 10;
        result |= digit << (4 * i);
        remaining /= 10;
    }
    result
}

/// IEEE 754-safe clamp for f64. See [`float_clamp_f32`] for semantics.
#[inline]
fn float_clamp_f64(val: f64, mn: f64, mx: f64) -> f64 {
    if val.is_nan() || mn.is_nan() || mx.is_nan() {
        return f64::NAN;
    }
    // MIN(MAX(IN, MN), MX), as for the integer handlers.
    let at_least_mn = if val < mn { mn } else { val };
    if at_least_mn > mx {
        mx
    } else {
        at_least_mn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_when_mux_id_then_selects_input_k() {
        let mut backing = [Slot::from_i32(0); 4];
        let mut stack = OperandStack::new(&mut backing);
        // K = 1, IN0 = 10, IN1 = 20.
        stack.push(Slot::from_i32(1)).unwrap();
        stack.push(Slot::from_i32(10)).unwrap();
        stack.push(Slot::from_i32(20)).unwrap();

        dispatch(opcode::builtin::MUX_I32_BASE + 2, &mut stack).unwrap();

        assert_eq!(stack.pop().unwrap().as_i32(), 20);
        assert_eq!(stack.len(), 0);
    }

    #[test]
    fn dispatch_when_mux_id_below_two_inputs_then_invalid_builtin_function() {
        let mut backing = [Slot::from_i32(0); 4];
        let mut stack = OperandStack::new(&mut backing);
        let id = opcode::builtin::MUX_I32_BASE + 1;

        let result = dispatch(id, &mut stack);

        assert_eq!(
            result,
            Err(Trap::InvalidBuiltinFunction(FunctionId::new(id)))
        );
    }
}
