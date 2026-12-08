//! Layout of a string value in the data region.
//!
//! Per ADR-0035 every STRING/WSTRING value in the data region is laid out as
//!
//! ```text
//! [max_length: u16][cur_length: u16][char_width: u16][data: max_length * char_width bytes]
//! ```
//!
//! The `char_width` field carries the per-code-unit byte width (1 for
//! STRING / Latin-1, 2 for WSTRING / UTF-16LE), so the payload of a
//! WSTRING is twice the payload of a STRING of the same declared length.
//!
//! This module is the single definition of that layout. Both the analyzer
//! (sizing slots for string variables and struct fields) and codegen
//! (emitting data-region offsets and strides) size strings through
//! [`string_region_size`] so the two cannot disagree, and code that reads a
//! string out of a data region outside the VM reads it through
//! [`StoredString::read`]. A value to store in a string is a [`StringRef`]:
//! its bytes and their encoding.

use crate::CharWidth;

/// Size in bytes of the string header
/// (`max_length: u16` + `cur_length: u16` + `char_width: u16`).
///
/// See the module documentation for the full layout.
pub const STRING_HEADER_BYTES: usize = 6;

/// Maximum length, in code units, of a STRING/WSTRING declared without an
/// explicit length (IEC 61131-3 implementation-defined default).
pub const DEFAULT_STRING_MAX_LENGTH: u16 = 254;

/// Total bytes a STRING/WSTRING value occupies in the data region: the
/// header plus `max_length * char_width` payload bytes.
///
/// `max_length` is in code units, not bytes — a `WSTRING[10]` has a
/// 10-code-unit maximum length and a 20-byte payload.
pub const fn string_region_size(max_length: u16, char_width: CharWidth) -> u32 {
    STRING_HEADER_BYTES as u32 + (max_length as u32) * (char_width.byte_width() as u32)
}

/// A string value as it sits in the data region: its header's capacity and
/// encoding, and the bytes of its current content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredString<'a> {
    /// The header's `max_length`: the capacity, in code units.
    pub max_length: u16,
    /// The header's `char_width`, which is also the encoding of `content`.
    pub char_width: CharWidth,
    /// The current content: `cur_length * char_width` bytes.
    pub content: &'a [u8],
}

/// Reasons a string value could not be read from a data region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringReadError {
    /// The header at the given offset would read past the end of the data
    /// region.
    OffsetOutOfBounds,
    /// The header was readable but `cur_length * char_width` content bytes
    /// would read past the end of the data region.
    LengthOutOfBounds,
    /// The header's `char_width` field is neither 1 nor 2.
    InvalidCharWidth,
}

impl<'a> StoredString<'a> {
    /// Reads the string value whose header starts at `data_offset` in
    /// `data_region`.
    ///
    /// The header's own `char_width` decides both how many bytes the content
    /// spans and how they are encoded, so no type information is needed.
    /// `cur_length` is checked against the end of the data region, not against
    /// `max_length`.
    pub fn read(data_region: &'a [u8], data_offset: u32) -> Result<Self, StringReadError> {
        let start = data_offset as usize;
        let header = start
            .checked_add(STRING_HEADER_BYTES)
            .and_then(|end| data_region.get(start..end))
            .ok_or(StringReadError::OffsetOutOfBounds)?;
        let field = |at: usize| u16::from_le_bytes([header[at], header[at + 1]]);

        let max_length = field(0);
        let cur_length = field(2) as usize;
        let char_width = u8::try_from(field(4))
            .ok()
            .and_then(|width| CharWidth::from_u8(width).ok())
            .ok_or(StringReadError::InvalidCharWidth)?;

        let content_start = start + STRING_HEADER_BYTES;
        let content = content_start
            .checked_add(cur_length * char_width.as_usize())
            .and_then(|end| data_region.get(content_start..end))
            .ok_or(StringReadError::LengthOutOfBounds)?;

        Ok(StoredString {
            max_length,
            char_width,
            content,
        })
    }
}

/// A string value to store: its bytes and their encoding, which is also the
/// width of each code unit.
///
/// The constructors check only that the bytes are whole code units. Whether
/// the code units are characters the program can hold is the caller's
/// concern; storing them never changes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringRef<'a> {
    char_width: CharWidth,
    bytes: &'a [u8],
}

impl<'a> StringRef<'a> {
    /// A `STRING` value: one Latin-1 byte per character.
    pub fn narrow(latin1: &'a [u8]) -> StringRef<'a> {
        StringRef {
            char_width: CharWidth::Narrow,
            bytes: latin1,
        }
    }

    /// A `WSTRING` value: UTF-16LE code units, two bytes each. `None` when
    /// `utf16le` has an odd number of bytes, so its last code unit is not
    /// whole.
    pub fn wide(utf16le: &'a [u8]) -> Option<StringRef<'a>> {
        utf16le.len().is_multiple_of(2).then_some(StringRef {
            char_width: CharWidth::Wide,
            bytes: utf16le,
        })
    }

    /// A value whose `bytes` the caller knows to be whole code units of
    /// `char_width`.
    #[cfg(feature = "std")]
    pub(crate) fn from_whole_code_units(char_width: CharWidth, bytes: &'a [u8]) -> StringRef<'a> {
        StringRef { char_width, bytes }
    }

    /// The encoding of [`bytes`](Self::bytes).
    pub fn char_width(&self) -> CharWidth {
        self.char_width
    }

    /// The value's bytes, in its encoding.
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// The number of code units: what a string header's `cur_length` holds
    /// for this value.
    pub fn len(&self) -> usize {
        self.bytes.len() / self.char_width.as_usize()
    }

    /// `true` for a value with no code units.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_region_size_when_narrow_then_header_plus_one_byte_per_code_unit() {
        assert_eq!(string_region_size(10, CharWidth::Narrow), 16);
    }

    #[test]
    fn string_region_size_when_wide_then_header_plus_two_bytes_per_code_unit() {
        assert_eq!(string_region_size(10, CharWidth::Wide), 26);
    }

    #[test]
    fn string_region_size_when_zero_length_then_header_only() {
        assert_eq!(
            string_region_size(0, CharWidth::Narrow),
            STRING_HEADER_BYTES as u32
        );
        assert_eq!(
            string_region_size(0, CharWidth::Wide),
            STRING_HEADER_BYTES as u32
        );
    }

    #[test]
    fn string_region_size_when_max_length_and_wide_then_does_not_overflow() {
        assert_eq!(
            string_region_size(u16::MAX, CharWidth::Wide),
            STRING_HEADER_BYTES as u32 + 2 * u16::MAX as u32
        );
    }

    #[test]
    fn string_region_size_when_default_max_length_then_matches_narrow_layout() {
        assert_eq!(
            string_region_size(DEFAULT_STRING_MAX_LENGTH, CharWidth::Narrow),
            260
        );
    }

    #[test]
    fn stored_string_read_when_narrow_then_header_fields_and_content() {
        // [max_length=8][cur_length=2][char_width=1] "hi" + unused capacity.
        let data = [8, 0, 2, 0, 1, 0, b'h', b'i', 0, 0, 0, 0, 0, 0];
        assert_eq!(
            StoredString::read(&data, 0),
            Ok(StoredString {
                max_length: 8,
                char_width: CharWidth::Narrow,
                content: b"hi",
            })
        );
    }

    /// A wide string's content is `cur_length * 2` bytes. Reading `cur_length`
    /// bytes instead would truncate `hi` to `h`.
    #[test]
    fn stored_string_read_when_wide_then_content_spans_two_bytes_per_code_unit() {
        // [max_length=4][cur_length=2][char_width=2] "hi" as UTF-16LE.
        let data = [4, 0, 2, 0, 2, 0, b'h', 0, b'i', 0, 0, 0, 0, 0];
        let stored = StoredString::read(&data, 0).unwrap();
        assert_eq!(stored.char_width, CharWidth::Wide);
        assert_eq!(stored.content, b"h\0i\0");
    }

    #[test]
    fn stored_string_read_when_offset_into_region_then_reads_that_value() {
        let data = [0xAA, 0xAA, 3, 0, 3, 0, 1, 0, b'a', b'b', b'c'];
        assert_eq!(StoredString::read(&data, 2).unwrap().content, b"abc");
    }

    #[test]
    fn stored_string_read_when_header_past_end_then_offset_error() {
        let data = [0u8; 4];
        assert_eq!(
            StoredString::read(&data, 0),
            Err(StringReadError::OffsetOutOfBounds)
        );
        assert_eq!(
            StoredString::read(&data, 8),
            Err(StringReadError::OffsetOutOfBounds)
        );
    }

    #[test]
    fn stored_string_read_when_cur_length_past_end_then_length_error() {
        let data = [100, 0, 100, 0, 1, 0, b's', b'h', b'o', b'r', b't'];
        assert_eq!(
            StoredString::read(&data, 0),
            Err(StringReadError::LengthOutOfBounds)
        );
    }

    #[test]
    fn stored_string_read_when_wide_cur_length_past_end_then_length_error() {
        // Four content bytes hold two code units, not four.
        let data = [4, 0, 4, 0, 2, 0, b'h', b'i', 0, 0];
        assert_eq!(
            StoredString::read(&data, 0),
            Err(StringReadError::LengthOutOfBounds)
        );
    }

    #[test]
    fn stored_string_read_when_char_width_not_one_or_two_then_char_width_error() {
        let data = [8, 0, 2, 0, 4, 0, b'h', b'i', 0, 0, 0, 0, 0, 0];
        assert_eq!(
            StoredString::read(&data, 0),
            Err(StringReadError::InvalidCharWidth)
        );
    }

    #[test]
    fn string_ref_narrow_when_bytes_then_one_code_unit_per_byte() {
        let value = StringRef::narrow(b"abc");
        assert_eq!(value.char_width(), CharWidth::Narrow);
        assert_eq!(value.bytes(), b"abc");
        assert_eq!(value.len(), 3);
        assert!(!value.is_empty());
    }

    #[test]
    fn string_ref_wide_when_even_bytes_then_two_bytes_per_code_unit() {
        let value = StringRef::wide(b"h\0i\0").unwrap();
        assert_eq!(value.char_width(), CharWidth::Wide);
        assert_eq!(value.bytes(), b"h\0i\0");
        assert_eq!(value.len(), 2);
    }

    #[test]
    fn string_ref_wide_when_odd_bytes_then_none() {
        assert_eq!(StringRef::wide(b"h\0i"), None);
    }

    #[test]
    fn string_ref_when_no_bytes_then_empty() {
        assert!(StringRef::narrow(b"").is_empty());
        assert_eq!(StringRef::wide(b"").unwrap().len(), 0);
    }
}
