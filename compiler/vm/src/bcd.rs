//! Binary-coded decimal (BCD) conversions: `BCD_TO_INT` and `INT_TO_BCD`.
//!
//! A BCD bit string holds one decimal digit in each nibble, most significant
//! first, so a `BYTE` holds two digits and an `LWORD` sixteen.
//!
//! A conversion's func_id names which way it goes, its width and the
//! alternative of the behavior policy that governs that way (ADR-0049; see
//! `ironplc_container::builtin::bcd`). [`dispatch`] runs a decoded ID and
//! holds no policy state: everything it needs is in the func_id.
//!
//! The `*_u8` to `*_u64` helpers run the func_ids from before the policies,
//! which codegen no longer emits. They keep the behavior those IDs always had
//! (a nibble above 9 counts as 0; a value with too many digits keeps its low
//! digits), so a container compiled before the policies runs as it did.

use ironplc_container::builtin::bcd::{Conversion, Encoding, Width};
use ironplc_container::policy::{BcdInvalidDigit, BcdOverflow};
use ironplc_container::Slot;

use crate::error::Trap;
use crate::stack::OperandStack;

/// Runs the BCD conversion `encoding` on the operand stack.
///
/// `BCD_TO_INT` pops the bit string (an I32 slot up to 32 bits, an I64 slot
/// for 64) and pushes its value in the same slot width. `INT_TO_BCD` pops
/// the value as an I64 slot read as unsigned and pushes the bit string in
/// the slot width of `encoding.width`.
pub(crate) fn dispatch(encoding: Encoding, stack: &mut OperandStack) -> Result<(), Trap> {
    let width = encoding.width;
    let result = match encoding.conversion {
        Conversion::BcdToInt(invalid_digit) => {
            let bits = match width {
                Width::B64 => stack.pop()?.as_i64() as u64,
                _ => stack.pop()?.as_i32() as u32 as u64 & low_bits_mask(width),
            };
            decode(width, bits, invalid_digit)?
        }
        Conversion::IntToBcd(overflow) => {
            let value = stack.pop()?.as_i64() as u64;
            encode(width, value, overflow)?
        }
    };
    // Up to 32 bits the result fits an I32 slot: a decoded DWORD is at most
    // 166_666_665 (every nibble 15 under `digit-value`), and an encoded one
    // is 32 bits wide.
    match width {
        Width::B64 => stack.push(Slot::from_i64(result as i64)),
        _ => stack.push(Slot::from_i32(result as u32 as i32)),
    }
}

/// The mask of the bits a bit string of `width` holds.
fn low_bits_mask(width: Width) -> u64 {
    u64::MAX >> (64 - width.bits())
}

/// Decodes `bits`, a bit string of `width`, under `invalid_digit`.
///
/// Each nibble is a decimal digit, most significant first. A nibble above 9
/// traps, makes the whole result 0, or counts at its own value, as
/// `invalid_digit` selects.
pub(crate) fn decode(width: Width, bits: u64, invalid_digit: BcdInvalidDigit) -> Result<u64, Trap> {
    let mut value: u64 = 0;
    for position in (0..width.digits()).rev() {
        let digit = (bits >> (4 * position)) & 0x0F;
        if digit > 9 {
            match invalid_digit {
                BcdInvalidDigit::Trap => return Err(Trap::BcdInvalidDigit { width, bits }),
                BcdInvalidDigit::Zero => return Ok(0),
                BcdInvalidDigit::DigitValue => {}
            }
        }
        // Sixteen digits of at most 15 stay below 2^64.
        value = value * 10 + digit;
    }
    Ok(value)
}

/// Encodes `value` as a bit string of `width` under `overflow`.
///
/// A value with more decimal digits than the bit string holds traps or keeps
/// its low digits, as `overflow` selects.
pub(crate) fn encode(width: Width, value: u64, overflow: BcdOverflow) -> Result<u64, Trap> {
    // 10^16 is the largest power needed, and fits a u64.
    let limit = 10u64.pow(width.digits());
    let kept = if value < limit {
        value
    } else {
        match overflow {
            BcdOverflow::Trap => return Err(Trap::BcdOverflow { width, value }),
            BcdOverflow::LowDigits => value % limit,
        }
    };
    let mut bits: u64 = 0;
    let mut remaining = kept;
    for position in 0..width.digits() {
        bits |= (remaining % 10) << (4 * position);
        remaining /= 10;
    }
    Ok(bits)
}

/// Decodes a BCD-encoded u8 (2 digits, max 99) to its integer value.
/// Invalid BCD nibbles (>9) are treated as 0.
#[inline]
pub(crate) fn bcd_to_int_u8(bcd: u8) -> u8 {
    let d1 = (bcd >> 4) & 0x0F;
    let d0 = bcd & 0x0F;
    let d1 = if d1 > 9 { 0 } else { d1 };
    let d0 = if d0 > 9 { 0 } else { d0 };
    d1 * 10 + d0
}

/// Decodes a BCD-encoded u16 (4 digits, max 9999) to its integer value.
#[inline]
pub(crate) fn bcd_to_int_u16(bcd: u16) -> u16 {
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
pub(crate) fn bcd_to_int_u32(bcd: u32) -> u32 {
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
pub(crate) fn bcd_to_int_u64(bcd: u64) -> u64 {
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
pub(crate) fn int_to_bcd_u8(val: u8) -> u8 {
    let val = val % 100;
    ((val / 10) << 4) | (val % 10)
}

/// Encodes a u16 value (max 9999) as BCD. Values > 9999 wrap.
#[inline]
pub(crate) fn int_to_bcd_u16(val: u16) -> u16 {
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
pub(crate) fn int_to_bcd_u32(val: u32) -> u32 {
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
pub(crate) fn int_to_bcd_u64(val: u64) -> u64 {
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
