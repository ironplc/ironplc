//! Rendering STRING and WSTRING values read from the data region.
//!
//! A string variable's slot in the variable table is unused: the bytes live in
//! the data region at the offset recorded by its
//! [`StringLayoutEntry`](crate::StringLayoutEntry). [`StoredString::read`]
//! reads the header and content there; this module renders the content as an
//! IEC 61131-3 literal. The header's own `char_width` decides the encoding,
//! which is why nothing here needs the variable's IEC type tag.
//!
//! Every surface that shows a string as text shows it through
//! [`string_literal`]: the renderer, for a string in the data region, and a
//! caller that kept the content of a string the data region no longer holds.

use std::format;
use std::string::String;

use crate::{CharWidth, StoredString, StringReadError};

/// Reads a string value from the data region at `data_offset` and renders it
/// as the [`string_literal`] of its content.
pub(super) fn read_string_value(
    data_region: &[u8],
    data_offset: u32,
) -> Result<String, StringReadError> {
    let stored = StoredString::read(data_region, data_offset)?;
    Ok(string_literal(stored.char_width, stored.content))
}

/// The IEC 61131-3 literal that a string with the bytes `content` is written
/// as: single-quoted for a narrow (Latin-1) string, double-quoted for a wide
/// (UTF-16LE) one, with `$` escapes for what is not printable ASCII.
///
/// `content` is what [`StoredString::content`] holds, without the header.
pub fn string_literal(char_width: CharWidth, content: &[u8]) -> String {
    match char_width {
        CharWidth::Narrow => format_narrow_literal(content),
        CharWidth::Wide => format_wide_literal(content),
    }
}

/// Renders Latin-1 STRING bytes as a single-quoted IEC 61131-3 literal.
///
/// Each byte is either passed through as printable ASCII, replaced with one of
/// the named `$`-escapes (`$T`, `$L`, `$P`, `$R`, `$$`, `$'`), or emitted as a
/// `$XX` two-digit hex escape. Bytes above `0x7E` are hex-escaped rather than
/// passed through: they are legal Latin-1, but a terminal or a web page reading
/// the output as UTF-8 would render them as replacement characters.
fn format_narrow_literal(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('\'');
    for &b in bytes {
        match b {
            b'$' => out.push_str("$$"),
            b'\'' => out.push_str("$'"),
            0x09 => out.push_str("$T"),
            0x0A => out.push_str("$L"),
            0x0C => out.push_str("$P"),
            0x0D => out.push_str("$R"),
            0x20..=0x7E => out.push(b as char),
            _ => out.push_str(&format!("${b:02X}")),
        }
    }
    out.push('\'');
    out
}

/// Renders UTF-16LE WSTRING bytes as a double-quoted IEC 61131-3 literal.
///
/// The wide form of the same escape rules, with `$"` in place of `$'` and the
/// four-hex-digit `$XXXX` escape IEC defines for double-quoted strings. Each
/// code unit is escaped on its own, so an unpaired surrogate renders as its own
/// escape instead of being lost to a replacement character.
///
/// A trailing odd byte (only reachable from a corrupt data region, since the
/// payload is `cur_length * 2` bytes) is dropped.
fn format_wide_literal(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('"');
    for pair in bytes.as_chunks::<2>().0 {
        let unit = u16::from_le_bytes(*pair);
        match unit {
            0x24 => out.push_str("$$"),
            0x22 => out.push_str("$\""),
            0x09 => out.push_str("$T"),
            0x0A => out.push_str("$L"),
            0x0C => out.push_str("$P"),
            0x0D => out.push_str("$R"),
            0x20..=0x7E => out.push(unit as u8 as char),
            _ => out.push_str(&format!("${unit:04X}")),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// Builds a data region holding one string value at offset 0.
    fn region(cur_len: u16, char_width: u16, payload: &[u8]) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&64u16.to_le_bytes());
        data.extend_from_slice(&cur_len.to_le_bytes());
        data.extend_from_slice(&char_width.to_le_bytes());
        data.extend_from_slice(payload);
        data
    }

    /// Encodes `text` as the UTF-16LE payload of a wide string.
    fn utf16(text: &str) -> (u16, Vec<u8>) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let bytes = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        (units.len() as u16, bytes)
    }

    #[test]
    fn read_string_value_when_narrow_then_single_quoted_literal() {
        let data = region(5, 1, b"hello_and_more");
        assert_eq!(read_string_value(&data, 0).unwrap(), "'hello'");
    }

    #[test]
    fn read_string_value_when_zero_length_then_empty_quotes() {
        let data = region(0, 1, b"");
        assert_eq!(read_string_value(&data, 0).unwrap(), "''");
    }

    #[test]
    fn read_string_value_when_wide_then_double_quoted_literal() {
        let (len, payload) = utf16("hello");
        let data = region(len, 2, &payload);
        assert_eq!(read_string_value(&data, 0).unwrap(), "\"hello\"");
    }

    #[test]
    fn read_string_value_when_wide_and_non_ascii_then_four_digit_hex_escape() {
        let (len, payload) = utf16("¤é");
        let data = region(len, 2, &payload);
        assert_eq!(read_string_value(&data, 0).unwrap(), "\"$00A4$00E9\"");
    }

    #[test]
    fn read_string_value_when_named_escapes_then_iec_form() {
        let data = region(9, 1, b"a\tb\nc\rd\x0Ce");
        assert_eq!(read_string_value(&data, 0).unwrap(), "'a$Tb$Lc$Rd$Pe'");
    }

    #[test]
    fn read_string_value_when_dollar_or_quote_then_doubled() {
        let data = region(10, 1, b"$1.50 'hi'");
        assert_eq!(read_string_value(&data, 0).unwrap(), "'$$1.50 $'hi$''");
    }

    #[test]
    fn read_string_value_when_wide_dollar_or_quote_then_doubled() {
        let (len, payload) = utf16("$a\"b");
        let data = region(len, 2, &payload);
        assert_eq!(read_string_value(&data, 0).unwrap(), "\"$$a$\"b\"");
    }

    #[test]
    fn read_string_value_when_null_or_high_byte_then_hex_escape() {
        let data = region(3, 1, &[0x00, 0x01, 0xFF]);
        assert_eq!(read_string_value(&data, 0).unwrap(), "'$00$01$FF'");
    }

    #[test]
    fn string_literal_when_narrow_then_single_quoted_with_escapes() {
        assert_eq!(string_literal(CharWidth::Narrow, b"it's\n"), "'it$'s$L'");
    }

    #[test]
    fn string_literal_when_wide_then_double_quoted_with_escapes() {
        let (_, content) = utf16("it's \u{E9}");
        assert_eq!(string_literal(CharWidth::Wide, &content), "\"it's $00E9\"");
    }
}
