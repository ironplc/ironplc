//! Writes a number's decimal text into a temp buffer as a narrow STRING.
//!
//! Shared by the numeric-to-STRING builtins (`CONV_*_TO_STR`), which the VM
//! handles inline because they need the temp buffer.

use core::fmt::{Display, Write};

use ironplc_container::{CharWidth, Slot, STRING_HEADER_BYTES};

use crate::error::Trap;
use crate::string_ops::{self, TempBufAllocator};

/// Formats `value` with `Display` straight into a newly allocated temp
/// buffer slot and returns the slot to push: the buffer index.
///
/// The result is narrow (numeric formatting is always ASCII). Text longer
/// than the slot's capacity is cut at the capacity, and nowhere before it.
pub(crate) fn num_to_str(
    value: impl Display,
    temp_alloc: &mut TempBufAllocator,
    temp_buf: &mut [u8],
    max_temp_buf_bytes: usize,
) -> Result<Slot, Trap> {
    let slot = temp_alloc.alloc(temp_buf.len(), CharWidth::Narrow)?;
    let (buf_idx, buf_start) = (slot.buf_idx as usize, slot.buf_start);
    let max_len = (max_temp_buf_bytes - STRING_HEADER_BYTES) as u16;
    let text_start = buf_start + STRING_HEADER_BYTES;
    let mut text = SlotText {
        bytes: &mut temp_buf[text_start..text_start + max_len as usize],
        len: 0,
    };
    let _ = write!(text, "{}", value);
    let cur_len = text.len as u16;
    string_ops::str_write_header(temp_buf, buf_start, max_len, cur_len, CharWidth::Narrow);
    Ok(Slot::from_i32(buf_idx as i32))
}

/// The text bytes of a temp buffer slot, written through `fmt::Write`.
///
/// Copies only what fits and stops silently at the end of `bytes`, so a
/// number's text is formatted in place with no intermediate buffer.
struct SlotText<'a> {
    bytes: &'a mut [u8],
    len: usize,
}

impl Write for SlotText<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let src = s.as_bytes();
        let to_copy = src.len().min(self.bytes.len() - self.len);
        self.bytes[self.len..self.len + to_copy].copy_from_slice(&src[..to_copy]);
        self.len += to_copy;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_at(temp_buf: &[u8], buf_start: usize) -> &[u8] {
        let cur_len = u16::from_le_bytes([temp_buf[buf_start + 2], temp_buf[buf_start + 3]]);
        &temp_buf
            [buf_start + STRING_HEADER_BYTES..buf_start + STRING_HEADER_BYTES + cur_len as usize]
    }

    #[test]
    fn num_to_str_when_negative_i32_then_writes_decimal_text() {
        let mut alloc = TempBufAllocator::new(32);
        let mut temp_buf = [0u8; 64];

        let slot = num_to_str(i32::MIN, &mut alloc, &mut temp_buf, 32).unwrap();

        assert_eq!(slot.as_i32(), 0);
        assert_eq!(text_at(&temp_buf, 0), b"-2147483648");
    }

    #[test]
    fn num_to_str_when_second_call_then_uses_next_slot() {
        let mut alloc = TempBufAllocator::new(32);
        let mut temp_buf = [0u8; 64];

        num_to_str(1u32, &mut alloc, &mut temp_buf, 32).unwrap();
        let slot = num_to_str(2.5f32, &mut alloc, &mut temp_buf, 32).unwrap();

        assert_eq!(slot.as_i32(), 1);
        assert_eq!(text_at(&temp_buf, 32), b"2.5");
    }

    #[test]
    fn num_to_str_when_text_longer_than_capacity_then_cut_at_capacity() {
        let mut alloc = TempBufAllocator::new(STRING_HEADER_BYTES + 4);
        let mut temp_buf = [0u8; STRING_HEADER_BYTES + 4];

        num_to_str(
            123456u32,
            &mut alloc,
            &mut temp_buf,
            STRING_HEADER_BYTES + 4,
        )
        .unwrap();

        assert_eq!(text_at(&temp_buf, 0), b"1234");
    }

    #[test]
    fn num_to_str_when_text_exactly_capacity_then_writes_whole_text() {
        let mut alloc = TempBufAllocator::new(STRING_HEADER_BYTES + 4);
        let mut temp_buf = [0u8; STRING_HEADER_BYTES + 4];

        num_to_str(-123i32, &mut alloc, &mut temp_buf, STRING_HEADER_BYTES + 4).unwrap();

        assert_eq!(text_at(&temp_buf, 0), b"-123");
    }

    #[test]
    fn num_to_str_when_i64_min_then_writes_decimal_text() {
        let mut alloc = TempBufAllocator::new(64);
        let mut temp_buf = [0u8; 64];

        num_to_str(i64::MIN, &mut alloc, &mut temp_buf, 64).unwrap();

        assert_eq!(text_at(&temp_buf, 0), b"-9223372036854775808");
    }

    #[test]
    fn num_to_str_when_u64_max_then_writes_decimal_text() {
        let mut alloc = TempBufAllocator::new(64);
        let mut temp_buf = [0u8; 64];

        num_to_str(u64::MAX, &mut alloc, &mut temp_buf, 64).unwrap();

        assert_eq!(text_at(&temp_buf, 0), b"18446744073709551615");
    }

    #[test]
    fn num_to_str_when_f64_text_longest_then_writes_whole_text() {
        const BYTES: usize = STRING_HEADER_BYTES + 512;
        // The longest text of any f64, and the longest of a large one.
        for value in [-2.225_073_858_507_201e-308, -f64::MAX, 5e-324, 1e300] {
            let mut alloc = TempBufAllocator::new(BYTES);
            let mut temp_buf = [0u8; BYTES];

            num_to_str(value, &mut alloc, &mut temp_buf, BYTES).unwrap();

            let expected = std::format!("{}", value);
            assert_eq!(text_at(&temp_buf, 0), expected.as_bytes());
        }
    }

    #[test]
    fn num_to_str_when_no_temp_buffer_then_trap() {
        let mut alloc = TempBufAllocator::new(0);
        let mut temp_buf = [0u8; 0];

        let result = num_to_str(1i32, &mut alloc, &mut temp_buf, 0);

        assert!(matches!(result, Err(Trap::TempBufferExhausted)));
    }
}
