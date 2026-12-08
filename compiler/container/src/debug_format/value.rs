//! The values a variable reads as, and how each is decoded from storage.
//!
//! [`Value`] and [`ValueType`] are the value-level view of a variable that
//! `specs/design/vm-variable-access.md` specifies. How a value of each type
//! sits in storage is decided here and in `encode`, once: [`VariableRenderer`]
//! decodes a slot through [`ValueType::decode_slot`] and then formats the
//! [`Value`], so its text is always the decoded value, and
//! `ironplc-vm-variables` reads and writes values through the same functions.
//!
//! [`VariableRenderer`]: super::VariableRenderer

use std::string::String;

use crate::debug_section::iec_type_tag;
use crate::{CharWidth, Slot};

/// Nanoseconds in one millisecond, the unit `TIME` and `LTIME` are stored in
/// ([ADR-0021](../../../../specs/adrs/0021-time-32bit-ltime-64bit.md)).
pub(super) const NANOS_PER_MILLISECOND: i128 = 1_000_000;

/// A variable's value, by kind rather than by declared width: the width is in
/// the variable's [`ValueType`].
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i128),
    Bits(u64),
    Real(f64),
    /// Signed nanoseconds.
    Duration(i128),
    String(String),
}

/// Why stored content has no [`Value`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// A `WSTRING` holds a surrogate code unit that is not part of a pair,
    /// which a Rust `String` cannot hold.
    UnpairedSurrogate,
}

impl Value {
    /// Decodes the content of a `STRING` or `WSTRING`: `content` holds its
    /// code units, in the encoding `char_width` names.
    ///
    /// A narrow string's bytes are Latin-1, so each is the character of the
    /// same code. A wide string's code units are UTF-16LE; a trailing odd
    /// byte, which only a corrupt data region holds, is ignored.
    pub fn decode_string(char_width: CharWidth, content: &[u8]) -> Result<Value, DecodeError> {
        let text = match char_width {
            CharWidth::Narrow => content.iter().map(|&byte| char::from(byte)).collect(),
            CharWidth::Wide => {
                let units = content
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes(*pair));
                char::decode_utf16(units)
                    .collect::<Result<String, _>>()
                    .map_err(|_| DecodeError::UnpairedSurrogate)?
            }
        };
        Ok(Value::String(text))
    }
}

/// The IEC type a variable reads and writes as.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Bool,
    Sint,
    Int,
    Dint,
    Lint,
    Usint,
    Uint,
    Udint,
    Ulint,
    Byte,
    Word,
    Dword,
    Lword,
    Real,
    Lreal,
    Time,
    Ltime,
    /// `STRING`, holding up to `capacity` single-byte characters.
    String {
        capacity: u16,
    },
    /// `WSTRING`, holding up to `capacity` UTF-16 code units.
    WString {
        capacity: u16,
    },
}

impl ValueType {
    /// The type of a variable with IEC type tag `tag` whose whole value is in
    /// its slot.
    ///
    /// `None` for `STRING` and `WSTRING`, whose value is in the data region,
    /// and for a tag with no [`ValueType`]: the calendar types, the
    /// aggregates and `OTHER`.
    pub fn from_slot_tag(tag: u8) -> Option<ValueType> {
        Some(match tag {
            iec_type_tag::BOOL => ValueType::Bool,
            iec_type_tag::SINT => ValueType::Sint,
            iec_type_tag::INT => ValueType::Int,
            iec_type_tag::DINT => ValueType::Dint,
            iec_type_tag::LINT => ValueType::Lint,
            iec_type_tag::USINT => ValueType::Usint,
            iec_type_tag::UINT => ValueType::Uint,
            iec_type_tag::UDINT => ValueType::Udint,
            iec_type_tag::ULINT => ValueType::Ulint,
            iec_type_tag::BYTE => ValueType::Byte,
            iec_type_tag::WORD => ValueType::Word,
            iec_type_tag::DWORD => ValueType::Dword,
            iec_type_tag::LWORD => ValueType::Lword,
            iec_type_tag::REAL => ValueType::Real,
            iec_type_tag::LREAL => ValueType::Lreal,
            iec_type_tag::TIME => ValueType::Time,
            iec_type_tag::LTIME => ValueType::Ltime,
            _ => return None,
        })
    }

    /// Decodes a slot holding a value of this type.
    ///
    /// Only the bits of the declared width are read, so an integer comes back
    /// in its type's range and a `REAL` is widened exactly. `None` for
    /// `STRING` and `WSTRING`, whose slot is unused.
    pub fn decode_slot(self, slot: Slot) -> Option<Value> {
        let raw = slot.as_u64();
        Some(match self {
            ValueType::Bool => Value::Bool(slot.as_i32() != 0),
            ValueType::Sint => Value::Int(i128::from(slot.as_i32() as i8)),
            ValueType::Int => Value::Int(i128::from(slot.as_i32() as i16)),
            ValueType::Dint => Value::Int(i128::from(slot.as_i32())),
            ValueType::Lint => Value::Int(i128::from(slot.as_i64())),
            ValueType::Usint => Value::Int(i128::from(raw as u8)),
            ValueType::Uint => Value::Int(i128::from(raw as u16)),
            ValueType::Udint => Value::Int(i128::from(raw as u32)),
            ValueType::Ulint => Value::Int(i128::from(raw)),
            ValueType::Byte => Value::Bits(u64::from(raw as u8)),
            ValueType::Word => Value::Bits(u64::from(raw as u16)),
            ValueType::Dword => Value::Bits(u64::from(raw as u32)),
            ValueType::Lword => Value::Bits(raw),
            ValueType::Real => Value::Real(f64::from(slot.as_f32())),
            ValueType::Lreal => Value::Real(slot.as_f64()),
            ValueType::Time => Value::Duration(i128::from(slot.as_i32()) * NANOS_PER_MILLISECOND),
            ValueType::Ltime => Value::Duration(i128::from(slot.as_i64()) * NANOS_PER_MILLISECOND),
            ValueType::String { .. } | ValueType::WString { .. } => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decodes `raw` as a slot of `value_type`.
    fn decode(value_type: ValueType, raw: u64) -> Option<Value> {
        value_type.decode_slot(Slot::from_u64(raw))
    }

    #[test]
    fn from_slot_tag_when_slot_type_then_its_value_type() {
        let cases = [
            (iec_type_tag::BOOL, ValueType::Bool),
            (iec_type_tag::SINT, ValueType::Sint),
            (iec_type_tag::INT, ValueType::Int),
            (iec_type_tag::DINT, ValueType::Dint),
            (iec_type_tag::LINT, ValueType::Lint),
            (iec_type_tag::USINT, ValueType::Usint),
            (iec_type_tag::UINT, ValueType::Uint),
            (iec_type_tag::UDINT, ValueType::Udint),
            (iec_type_tag::ULINT, ValueType::Ulint),
            (iec_type_tag::BYTE, ValueType::Byte),
            (iec_type_tag::WORD, ValueType::Word),
            (iec_type_tag::DWORD, ValueType::Dword),
            (iec_type_tag::LWORD, ValueType::Lword),
            (iec_type_tag::REAL, ValueType::Real),
            (iec_type_tag::LREAL, ValueType::Lreal),
            (iec_type_tag::TIME, ValueType::Time),
            (iec_type_tag::LTIME, ValueType::Ltime),
        ];
        for (tag, value_type) in cases {
            assert_eq!(ValueType::from_slot_tag(tag), Some(value_type), "tag {tag}");
        }
    }

    #[test]
    fn from_slot_tag_when_value_not_in_slot_or_no_value_type_then_none() {
        let tags = [
            iec_type_tag::STRING,
            iec_type_tag::WSTRING,
            iec_type_tag::DATE,
            iec_type_tag::LDATE,
            iec_type_tag::TIME_OF_DAY,
            iec_type_tag::LTOD,
            iec_type_tag::DATE_AND_TIME,
            iec_type_tag::LDT,
            iec_type_tag::STRUCT,
            iec_type_tag::ARRAY,
            iec_type_tag::FB_INSTANCE,
            iec_type_tag::OTHER,
        ];
        for tag in tags {
            assert_eq!(ValueType::from_slot_tag(tag), None, "tag {tag}");
        }
    }

    #[test]
    fn decode_slot_when_bool_then_true_for_any_nonzero_low_word() {
        assert_eq!(decode(ValueType::Bool, 0), Some(Value::Bool(false)));
        assert_eq!(decode(ValueType::Bool, 1), Some(Value::Bool(true)));
        assert_eq!(
            decode(ValueType::Bool, 0xFFFF_FFFF),
            Some(Value::Bool(true))
        );
        assert_eq!(
            decode(ValueType::Bool, 0x1_0000_0000),
            Some(Value::Bool(false))
        );
    }

    #[test]
    fn decode_slot_when_signed_integer_then_value_at_declared_width() {
        let all_ones = u64::MAX;
        assert_eq!(decode(ValueType::Sint, all_ones), Some(Value::Int(-1)));
        assert_eq!(decode(ValueType::Int, all_ones), Some(Value::Int(-1)));
        assert_eq!(decode(ValueType::Dint, all_ones), Some(Value::Int(-1)));
        assert_eq!(decode(ValueType::Lint, all_ones), Some(Value::Int(-1)));
        assert_eq!(decode(ValueType::Sint, 0x180), Some(Value::Int(-128)));
        assert_eq!(decode(ValueType::Int, 0x1_7FFF), Some(Value::Int(32767)));
    }

    #[test]
    fn decode_slot_when_unsigned_integer_then_value_at_declared_width() {
        let all_ones = u64::MAX;
        assert_eq!(decode(ValueType::Usint, all_ones), Some(Value::Int(255)));
        assert_eq!(decode(ValueType::Uint, all_ones), Some(Value::Int(65535)));
        assert_eq!(
            decode(ValueType::Udint, all_ones),
            Some(Value::Int(4_294_967_295))
        );
        assert_eq!(
            decode(ValueType::Ulint, all_ones),
            Some(Value::Int(18_446_744_073_709_551_615))
        );
    }

    #[test]
    fn decode_slot_when_bit_string_then_bits_at_declared_width() {
        let raw = 0x0123_4567_89AB_CDEF;
        assert_eq!(decode(ValueType::Byte, raw), Some(Value::Bits(0xEF)));
        assert_eq!(decode(ValueType::Word, raw), Some(Value::Bits(0xCDEF)));
        assert_eq!(
            decode(ValueType::Dword, raw),
            Some(Value::Bits(0x89AB_CDEF))
        );
        assert_eq!(decode(ValueType::Lword, raw), Some(Value::Bits(raw)));
    }

    #[test]
    fn decode_slot_when_real_then_widened_exactly() {
        let real = 1.1_f32;
        assert_eq!(
            decode(ValueType::Real, real.to_bits() as u64),
            Some(Value::Real(f64::from(real)))
        );
        assert_eq!(
            decode(ValueType::Lreal, 1.1_f64.to_bits()),
            Some(Value::Real(1.1))
        );
    }

    #[test]
    fn decode_slot_when_duration_then_nanoseconds() {
        assert_eq!(
            decode(ValueType::Time, 1500),
            Some(Value::Duration(1_500_000_000))
        );
        assert_eq!(
            decode(ValueType::Time, 0xFFFF_FFFF),
            Some(Value::Duration(-1_000_000))
        );
        assert_eq!(
            decode(ValueType::Ltime, i64::MIN as u64),
            Some(Value::Duration(i128::from(i64::MIN) * 1_000_000))
        );
    }

    #[test]
    fn decode_string_when_narrow_then_latin1_characters() {
        assert_eq!(
            Value::decode_string(CharWidth::Narrow, &[0x41, 0xB0, 0xFF]),
            Ok(Value::String(String::from("A°ÿ")))
        );
    }

    #[test]
    fn decode_string_when_wide_then_utf16_characters() {
        assert_eq!(
            Value::decode_string(CharWidth::Wide, &[0x41, 0x00, 0x49, 0x7B]),
            Ok(Value::String(String::from("A等")))
        );
    }

    #[test]
    fn decode_string_when_wide_surrogate_pair_then_one_character() {
        let content: std::vec::Vec<u8> = "😀".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(
            Value::decode_string(CharWidth::Wide, &content),
            Ok(Value::String(String::from("😀")))
        );
    }

    #[test]
    fn decode_string_when_wide_unpaired_surrogate_then_error() {
        assert_eq!(
            Value::decode_string(CharWidth::Wide, &[0x41, 0x00, 0x00, 0xD8]),
            Err(DecodeError::UnpairedSurrogate)
        );
    }

    #[test]
    fn decode_string_when_empty_then_empty_text() {
        assert_eq!(
            Value::decode_string(CharWidth::Narrow, &[]),
            Ok(Value::String(String::new()))
        );
    }

    #[test]
    fn decode_slot_when_string_then_none() {
        assert_eq!(decode(ValueType::String { capacity: 10 }, 0), None);
        assert_eq!(decode(ValueType::WString { capacity: 10 }, 0), None);
    }
}
