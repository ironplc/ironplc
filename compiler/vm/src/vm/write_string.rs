//! Storing a `STRING` or `WSTRING` value from outside the program.
//!
//! The dispatch loop writes strings through its opcodes; this is the one
//! other way a string's bytes change, for an embedder that sets a variable's
//! value. It keeps the header invariants of ADR-0035: the header's
//! `max_length` and `char_width` stay as the program set them, and
//! `cur_length` never exceeds `max_length`.

use ironplc_container::{StringRef, STRING_HEADER_BYTES};

use super::VmRunning;
use crate::error::Trap;
use crate::string_ops;

impl VmRunning<'_> {
    /// Stores `value` in the string whose header is at `data_offset` in the
    /// data region: copies its bytes after the header and sets the header's
    /// `cur_length`. Nothing else changes: not the header's `max_length` or
    /// `char_width`, not the variable's slot, and not the bytes past the new
    /// content.
    ///
    /// # Errors
    ///
    /// Each error leaves the data region unchanged.
    ///
    /// - [`Trap::DataRegionOutOfBounds`] when the string's header, or the
    ///   capacity its `max_length` gives, lies outside the data region.
    /// - [`Trap::InvalidCharWidth`] when the header's `char_width` is not 1
    ///   or 2.
    /// - [`Trap::EncodingMismatch`] when the header's `char_width` differs
    ///   from the value's.
    /// - [`Trap::StringCapacityExceeded`] when the value has more code units
    ///   than the header's `max_length`. The caller checks this first, so
    ///   that an over-long value is refused rather than cut; reaching it is
    ///   a defect in the caller.
    pub fn write_string(&mut self, data_offset: u32, value: StringRef<'_>) -> Result<(), Trap> {
        store(self.data_region, data_offset, value)
    }
}

/// Stores `value` in the string whose header is at `data_offset` in
/// `data_region`, as [`VmRunning::write_string`] describes. Every check comes
/// before the first byte changes.
fn store(data_region: &mut [u8], data_offset: u32, value: StringRef<'_>) -> Result<(), Trap> {
    let out_of_bounds = || Trap::DataRegionOutOfBounds(data_offset);
    // Checked arithmetic so an offset near u32::MAX cannot wrap into a
    // valid-looking range on a 32-bit target.
    let fits = |end: Option<usize>| end.is_some_and(|end| end <= data_region.len());

    let offset = data_offset as usize;
    let content_start = offset.checked_add(STRING_HEADER_BYTES);
    if !fits(content_start) {
        return Err(out_of_bounds());
    }
    let content_start = offset + STRING_HEADER_BYTES;

    let char_width = string_ops::str_read_char_width(data_region, offset)?;
    let capacity = string_ops::str_read_max_len(data_region, offset);
    if !fits(content_start.checked_add(capacity as usize * char_width.as_usize())) {
        return Err(out_of_bounds());
    }
    string_ops::verify_encoding(char_width, value.char_width())?;
    let length = value.len();
    if length > capacity as usize {
        return Err(Trap::StringCapacityExceeded { capacity, length });
    }

    let bytes = value.bytes();
    data_region[content_start..content_start + bytes.len()].copy_from_slice(bytes);
    string_ops::str_write_cur_len(data_region, offset, length as u16);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use ironplc_container::{opcode, Container, ContainerBuilder, FunctionId, StringRef, VarIndex};
    use spec_test_macro::spec_test;

    use crate::error::Trap;
    use crate::test_support::load_and_start;
    use crate::VmBuffers;

    /// The size of every test's data region.
    const REGION_BYTES: u32 = 64;
    /// Where every test's string header starts.
    const AT: u32 = 8;
    /// What every byte of the data region outside the header holds, so a
    /// test can tell a byte the write changed from one it left alone.
    const FILL: u8 = 0xEE;

    /// A string header: capacity and current length in code units, and the
    /// raw `char_width` field.
    #[derive(Clone, Copy)]
    struct Header {
        max_length: u16,
        cur_length: u16,
        char_width: u16,
    }

    const NARROW_8: Header = Header {
        max_length: 8,
        cur_length: 2,
        char_width: 1,
    };
    const WIDE_4: Header = Header {
        max_length: 4,
        cur_length: 1,
        char_width: 2,
    };

    /// What a write did: its result, and the data region before and after.
    struct Outcome {
        result: Result<(), Trap>,
        before: Vec<u8>,
        after: Vec<u8>,
    }

    fn container() -> Container {
        ContainerBuilder::new()
            .num_variables(1)
            .data_region_bytes(REGION_BYTES)
            .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 1, 0)
            .add_function(FunctionId::SCAN, &[opcode::RET_VOID], 0, 1, 0)
            .init_function_id(FunctionId::INIT)
            .entry_function_id(FunctionId::SCAN)
            .max_call_depth(1)
            .build()
    }

    /// Writes `value` at `data_offset` into a running VM whose data region
    /// holds `header` at [`AT`] and [`FILL`] everywhere else.
    fn write(header: Header, data_offset: u32, value: StringRef<'_>) -> Outcome {
        let container = container();
        let mut buffers = VmBuffers::from_container(&container);
        buffers.data_region.fill(FILL);
        let at = AT as usize;
        for (index, field) in [header.max_length, header.cur_length, header.char_width]
            .into_iter()
            .enumerate()
        {
            buffers.data_region[at + 2 * index..at + 2 * index + 2]
                .copy_from_slice(&field.to_le_bytes());
        }
        let before = buffers.data_region.clone();

        let mut vm = load_and_start(&container, &mut buffers).unwrap();
        let result = vm.write_string(data_offset, value);
        Outcome {
            result,
            before,
            after: vm.data_region().to_vec(),
        }
    }

    /// The bytes of `outcome`'s data region after the write that differ from
    /// before it, by offset.
    fn changed(outcome: &Outcome) -> Vec<(usize, u8)> {
        outcome
            .before
            .iter()
            .zip(&outcome.after)
            .enumerate()
            .filter(|(_, (before, after))| before != after)
            .map(|(offset, (_, after))| (offset, *after))
            .collect()
    }

    /// Asserts that `outcome` is the error `trap` and left the data region as
    /// it was (REQ-VA-vm-013).
    fn assert_refused(outcome: Outcome, trap: Trap) {
        assert_eq!(outcome.result, Err(trap));
        assert_eq!(outcome.after, outcome.before);
    }

    /// REQ-VA-vm-012: the value's bytes follow the header, `cur_length` is
    /// the value's length, and no other byte changes.
    #[spec_test(REQ_VA_vm_012)]
    fn write_string_when_narrow_value_fits_then_stores_content_and_cur_length() {
        let outcome = write(NARROW_8, AT, StringRef::narrow(b"abc"));

        assert_eq!(outcome.result, Ok(()));
        assert_eq!(
            changed(&outcome),
            vec![(10, 3), (14, b'a'), (15, b'b'), (16, b'c')]
        );
    }

    /// REQ-VA-vm-012: a wide value is stored as its UTF-16LE code units, and
    /// `cur_length` counts code units, not bytes.
    #[spec_test(REQ_VA_vm_012)]
    fn write_string_when_wide_value_fits_then_stores_code_units() {
        let outcome = write(WIDE_4, AT, StringRef::wide(b"h\0i\0").unwrap());

        assert_eq!(outcome.result, Ok(()));
        assert_eq!(
            changed(&outcome),
            vec![(10, 2), (14, b'h'), (15, 0), (16, b'i'), (17, 0)]
        );
    }

    /// REQ-VA-vm-011, REQ-VA-vm-012: a value exactly as long as the capacity
    /// fits.
    #[spec_test(REQ_VA_vm_011)]
    #[spec_test(REQ_VA_vm_012)]
    fn write_string_when_value_fills_capacity_then_stores_it() {
        let outcome = write(NARROW_8, AT, StringRef::narrow(b"12345678"));

        assert_eq!(outcome.result, Ok(()));
        assert_eq!(&outcome.after[14..22], b"12345678");
        assert_eq!(&outcome.after[10..12], &8u16.to_le_bytes());
    }

    /// REQ-VA-vm-012: an empty value empties the string, and the bytes of the
    /// old content stay where they were.
    #[spec_test(REQ_VA_vm_012)]
    fn write_string_when_empty_value_then_cur_length_zero() {
        let outcome = write(NARROW_8, AT, StringRef::narrow(b""));

        assert_eq!(outcome.result, Ok(()));
        // Only the low byte of `cur_length` (2) changes; the high byte was
        // already zero.
        assert_eq!(changed(&outcome), vec![(10, 0)]);
    }

    /// REQ-VA-vm-012: the variable's slot keeps its value.
    #[spec_test(REQ_VA_vm_012)]
    fn write_string_when_stored_then_slot_unchanged() {
        let container = container();
        let mut buffers = VmBuffers::from_container(&container);
        buffers.data_region[..6].copy_from_slice(&[8, 0, 0, 0, 1, 0]);
        let mut vm = load_and_start(&container, &mut buffers).unwrap();
        vm.write_variable_raw(VarIndex::new(0), 0x0123_4567_89AB_CDEF)
            .unwrap();

        vm.write_string(0, StringRef::narrow(b"abc")).unwrap();

        assert_eq!(
            vm.read_variable_raw(VarIndex::new(0)),
            Ok(0x0123_4567_89AB_CDEF)
        );
    }

    /// REQ-VA-vm-011, REQ-VA-vm-013: a value longer than the capacity is
    /// refused, naming both lengths, and nothing is stored.
    #[spec_test(REQ_VA_vm_011)]
    #[spec_test(REQ_VA_vm_013)]
    fn write_string_when_value_longer_than_capacity_then_capacity_exceeded() {
        let outcome = write(NARROW_8, AT, StringRef::narrow(b"123456789"));

        assert_refused(
            outcome,
            Trap::StringCapacityExceeded {
                capacity: 8,
                length: 9,
            },
        );
    }

    /// REQ-VA-vm-011: the capacity of a wide string is in code units.
    #[spec_test(REQ_VA_vm_011)]
    fn write_string_when_wide_value_longer_than_capacity_then_capacity_exceeded() {
        let outcome = write(WIDE_4, AT, StringRef::wide(b"a\0b\0c\0d\0e\0").unwrap());

        assert_refused(
            outcome,
            Trap::StringCapacityExceeded {
                capacity: 4,
                length: 5,
            },
        );
    }

    /// REQ-VA-vm-010, REQ-VA-vm-013: a header that runs past the end of the
    /// data region is out of bounds.
    #[spec_test(REQ_VA_vm_010)]
    #[spec_test(REQ_VA_vm_013)]
    fn write_string_when_header_past_region_then_out_of_bounds() {
        let offset = REGION_BYTES - 4;
        let outcome = write(NARROW_8, offset, StringRef::narrow(b""));

        assert_refused(outcome, Trap::DataRegionOutOfBounds(offset));
    }

    /// REQ-VA-vm-010: an offset at the top of the `u32` range is out of
    /// bounds rather than wrapping round to the start of the region.
    #[spec_test(REQ_VA_vm_010)]
    fn write_string_when_offset_near_u32_max_then_out_of_bounds() {
        let outcome = write(NARROW_8, u32::MAX - 2, StringRef::narrow(b""));

        assert_refused(outcome, Trap::DataRegionOutOfBounds(u32::MAX - 2));
    }

    /// REQ-VA-vm-010, REQ-VA-vm-013: a capacity that runs past the end of the
    /// data region is out of bounds, even for a value that would fit inside
    /// the region.
    #[spec_test(REQ_VA_vm_010)]
    #[spec_test(REQ_VA_vm_013)]
    fn write_string_when_capacity_past_region_then_out_of_bounds() {
        let header = Header {
            max_length: 100,
            ..NARROW_8
        };
        let outcome = write(header, AT, StringRef::narrow(b"a"));

        assert_refused(outcome, Trap::DataRegionOutOfBounds(AT));
    }

    /// REQ-VA-vm-010, REQ-VA-vm-013: a header whose `char_width` is neither 1
    /// nor 2 is refused.
    #[spec_test(REQ_VA_vm_010)]
    #[spec_test(REQ_VA_vm_013)]
    fn write_string_when_char_width_invalid_then_invalid_char_width() {
        let header = Header {
            char_width: 7,
            ..NARROW_8
        };
        let outcome = write(header, AT, StringRef::narrow(b"a"));

        assert_refused(outcome, Trap::InvalidCharWidth(7));
    }

    /// REQ-VA-vm-010, REQ-VA-vm-013: a narrow value is not stored in a wide
    /// string.
    #[spec_test(REQ_VA_vm_010)]
    #[spec_test(REQ_VA_vm_013)]
    fn write_string_when_narrow_value_into_wide_string_then_encoding_mismatch() {
        let outcome = write(WIDE_4, AT, StringRef::narrow(b"ab"));

        assert_refused(
            outcome,
            Trap::EncodingMismatch {
                expected: 2,
                actual: 1,
            },
        );
    }

    /// REQ-VA-vm-010, REQ-VA-vm-013: a wide value is not stored in a narrow
    /// string.
    #[spec_test(REQ_VA_vm_010)]
    #[spec_test(REQ_VA_vm_013)]
    fn write_string_when_wide_value_into_narrow_string_then_encoding_mismatch() {
        let outcome = write(NARROW_8, AT, StringRef::wide(b"a\0").unwrap());

        assert_refused(
            outcome,
            Trap::EncodingMismatch {
                expected: 1,
                actual: 2,
            },
        );
    }
}
