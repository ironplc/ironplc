//! Writes a number's decimal text into a temp buffer as a narrow STRING.
//!
//! Shared by the numeric-to-STRING builtins (`CONV_*_TO_STR`), which the VM
//! handles inline because they need the temp buffer.

use core::fmt::{Display, Write};

use ironplc_container::{CharWidth, Slot, STRING_HEADER_BYTES};

use crate::error::Trap;
use crate::string_ops::{self, TempBufAllocator};

/// Formats `value` with `Display` into a newly allocated temp buffer slot
/// and returns the slot to push: the buffer index.
///
/// The result is narrow (numeric formatting is always ASCII). Text longer
/// than the slot's capacity is cut at the capacity.
pub(crate) fn num_to_str(
    value: impl Display,
    temp_alloc: &mut TempBufAllocator,
    temp_buf: &mut [u8],
    max_temp_buf_bytes: usize,
) -> Result<Slot, Trap> {
    let mut fmt_buf = StackFmtBuf::new();
    let _ = write!(fmt_buf, "{}", value);
    let bytes = fmt_buf.as_bytes();
    let slot = temp_alloc.alloc(temp_buf.len(), CharWidth::Narrow)?;
    let (buf_idx, buf_start) = (slot.buf_idx as usize, slot.buf_start);
    let max_len = (max_temp_buf_bytes - STRING_HEADER_BYTES) as u16;
    let cur_len = (bytes.len() as u16).min(max_len);
    string_ops::str_write_header(temp_buf, buf_start, max_len, cur_len, CharWidth::Narrow);
    temp_buf[buf_start + STRING_HEADER_BYTES..buf_start + STRING_HEADER_BYTES + cur_len as usize]
        .copy_from_slice(&bytes[..cur_len as usize]);
    Ok(Slot::from_i32(buf_idx as i32))
}

/// A small stack-allocated buffer for formatting numbers as strings,
/// to avoid heap allocation. 48 bytes is enough for any i32, u32, or f32
/// decimal representation.
struct StackFmtBuf {
    buf: [u8; 48],
    len: usize,
}

impl StackFmtBuf {
    fn new() -> Self {
        Self {
            buf: [0u8; 48],
            len: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl Write for StackFmtBuf {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let bytes = s.as_bytes();
        let remaining = self.buf.len() - self.len;
        let to_copy = bytes.len().min(remaining);
        self.buf[self.len..self.len + to_copy].copy_from_slice(&bytes[..to_copy]);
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
    fn num_to_str_when_no_temp_buffer_then_trap() {
        let mut alloc = TempBufAllocator::new(0);
        let mut temp_buf = [0u8; 0];

        let result = num_to_str(1i32, &mut alloc, &mut temp_buf, 0);

        assert!(matches!(result, Err(Trap::TempBufferExhausted)));
    }
}
