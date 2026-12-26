//! Encoding a [`Value`] the way a variable of a [`ValueType`] holds it.
//!
//! The counterpart of [`ValueType::decode_slot`] and [`Value::decode_string`]:
//! a value encoded here and stored is what the program would hold had it
//! assigned that value, so decoding it gives the value back
//! (`specs/design/vm-variable-access.md` §1.2).

use std::vec::Vec;

use super::calendar;
use super::value::{Value, ValueType, NANOS_PER_MILLISECOND};
use crate::{CharWidth, Slot, StringRef};

/// A value encoded for the storage a variable of its type uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Encoded {
    /// The whole value, as the variable's slot holds it.
    Slot(Slot),
    /// The content of a `STRING` or `WSTRING`, which lives in the data region
    /// rather than in the variable's slot.
    String(EncodedString),
}

/// The content of a string value: its code units in the encoding of the
/// string's type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedString {
    char_width: CharWidth,
    bytes: Vec<u8>,
}

impl EncodedString {
    /// The content as a value to store in a string.
    pub fn as_string_ref(&self) -> StringRef<'_> {
        StringRef::from_whole_code_units(self.char_width, &self.bytes)
    }
}

/// Why a value cannot be stored in a variable of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeError {
    /// The value is of another kind than the type holds, such as an `Int`
    /// for a `BOOL`.
    TypeMismatch,
    /// The value is of the type's kind, but the type cannot hold it exactly.
    OutOfRange,
    /// A character the string's encoding cannot hold. `position` counts the
    /// value's characters from 0.
    CharacterNotRepresentable { character: char, position: usize },
    /// A string value of `length` code units, more than the type's
    /// `capacity`.
    TooLong { capacity: u16, length: usize },
    /// An enumeration's value, which only its members encode
    /// (`EnumDefEntry::encode`): [`ValueType::Enumerated`] does not carry
    /// them.
    NeedsMembers,
}

impl ValueType {
    /// Encodes `value` as a variable of this type holds it.
    ///
    /// The kind of `value` must be the kind this type reads as, and the value
    /// one the type holds: an integer inside the type's range, bits that fit
    /// its width, a duration of whole milliseconds inside its range, a date
    /// from 1970-01-01 inside its range, a time of day of whole milliseconds,
    /// a date and time of whole seconds from 1970-01-01-00:00:00 inside its
    /// range, a string whose characters its encoding holds and whose length
    /// is within its capacity. A `REAL` is rounded to the nearest `REAL`, as
    /// `LREAL_TO_REAL` rounds it; a finite value beyond its range is out of
    /// range. An enumeration's value needs its members
    /// ([`EncodeError::NeedsMembers`]).
    pub fn encode(self, value: &Value) -> Result<Encoded, EncodeError> {
        // Every value of 32 bits or fewer is held as the VM's 32-bit
        // operations push it: sign-extended from its `i32` form, so a `UDINT`
        // above `i32::MAX` fills the slot's high half with ones.
        let slot = match (self, value) {
            (ValueType::Bool, Value::Bool(b)) => Slot::from_i32(i32::from(*b)),
            (ValueType::Sint, Value::Int(i)) => Slot::from_i32(fit::<i8, _>(*i)?.into()),
            (ValueType::Int, Value::Int(i)) => Slot::from_i32(fit::<i16, _>(*i)?.into()),
            (ValueType::Dint, Value::Int(i)) => Slot::from_i32(fit(*i)?),
            (ValueType::Lint, Value::Int(i)) => Slot::from_i64(fit(*i)?),
            (ValueType::Usint, Value::Int(i)) => Slot::from_i32(fit::<u8, _>(*i)?.into()),
            (ValueType::Uint, Value::Int(i)) => Slot::from_i32(fit::<u16, _>(*i)?.into()),
            (ValueType::Udint, Value::Int(i)) => Slot::from_i32(fit::<u32, _>(*i)? as i32),
            (ValueType::Ulint, Value::Int(i)) => Slot::from_u64(fit(*i)?),
            (ValueType::Byte, Value::Bits(b)) => Slot::from_i32(fit::<u8, _>(*b)?.into()),
            (ValueType::Word, Value::Bits(b)) => Slot::from_i32(fit::<u16, _>(*b)?.into()),
            (ValueType::Dword, Value::Bits(b)) => Slot::from_i32(fit::<u32, _>(*b)? as i32),
            (ValueType::Lword, Value::Bits(b)) => Slot::from_u64(*b),
            (ValueType::Real, Value::Real(r)) => Slot::from_f32(to_real(*r)?),
            (ValueType::Lreal, Value::Real(r)) => Slot::from_f64(*r),
            (ValueType::Time, Value::Duration(nanos)) => {
                Slot::from_i32(fit(whole_milliseconds(*nanos)?)?)
            }
            (ValueType::TimeUnsigned, Value::Duration(nanos)) => {
                low_half(fit::<u32, _>(whole_milliseconds(*nanos)?)?.into())?
            }
            (ValueType::Ltime, Value::Duration(nanos)) => Slot::from_i64(fit(*nanos)?),
            (ValueType::LtimeUnsigned, Value::Duration(nanos)) => Slot::from_u64(fit(*nanos)?),
            (ValueType::Date, Value::Date(date)) => {
                low_half(in_range(calendar::seconds_from_date(*date))?)?
            }
            (ValueType::Ldate, Value::Date(date)) => {
                Slot::from_u64(in_range(calendar::seconds_from_date(*date))?)
            }
            (ValueType::TimeOfDay, Value::TimeOfDay(time)) => {
                low_half(in_range(calendar::milliseconds_from_time_of_day(*time))?)?
            }
            (ValueType::LtimeOfDay, Value::TimeOfDay(time)) => {
                Slot::from_u64(in_range(calendar::milliseconds_from_time_of_day(*time))?)
            }
            (ValueType::DateAndTime, Value::DateAndTime(stamp)) => {
                low_half(in_range(calendar::seconds_from_date_and_time(*stamp))?)?
            }
            (ValueType::LdateAndTime, Value::DateAndTime(stamp)) => {
                Slot::from_u64(in_range(calendar::seconds_from_date_and_time(*stamp))?)
            }
            (ValueType::String { capacity }, Value::String(text)) => {
                return encode_string(text, CharWidth::Narrow, capacity).map(Encoded::String)
            }
            (ValueType::WString { capacity }, Value::String(text)) => {
                return encode_string(text, CharWidth::Wide, capacity).map(Encoded::String)
            }
            (ValueType::Enumerated, _) => return Err(EncodeError::NeedsMembers),
            _ => return Err(EncodeError::TypeMismatch),
        };
        Ok(Encoded::Slot(slot))
    }
}

/// `value` as a `T`, or [`EncodeError::OutOfRange`] when `T` cannot hold it.
fn fit<T: TryFrom<S>, S>(value: S) -> Result<T, EncodeError> {
    T::try_from(value).map_err(|_| EncodeError::OutOfRange)
}

/// `count`, or [`EncodeError::OutOfRange`] when it is `None`.
fn in_range(count: Option<u64>) -> Result<u64, EncodeError> {
    count.ok_or(EncodeError::OutOfRange)
}

/// The slot holding the unsigned 32-bit `count` of a `DATE`, `TIME_OF_DAY` or
/// `DATE_AND_TIME`, as the VM's 32-bit operations push it: sign-extended from
/// its `i32` form.
fn low_half(count: u64) -> Result<Slot, EncodeError> {
    Ok(Slot::from_i32(fit::<u32, _>(count)? as i32))
}

/// `value` rounded to the nearest `REAL`, as `LREAL_TO_REAL` rounds it. An
/// infinity or a NaN stays one; a finite value that rounds to an infinity is
/// out of range.
fn to_real(value: f64) -> Result<f32, EncodeError> {
    let real = value as f32;
    if value.is_finite() && real.is_infinite() {
        return Err(EncodeError::OutOfRange);
    }
    Ok(real)
}

/// The whole milliseconds in a duration of `nanos` nanoseconds, the unit
/// `TIME` is held in, or [`EncodeError::OutOfRange`] when it has a finer
/// part.
fn whole_milliseconds(nanos: i128) -> Result<i128, EncodeError> {
    if nanos % NANOS_PER_MILLISECOND != 0 {
        return Err(EncodeError::OutOfRange);
    }
    Ok(nanos / NANOS_PER_MILLISECOND)
}

/// Encodes `text` as the content of a string of encoding `char_width` and
/// capacity `capacity`.
///
/// A narrow string holds the characters from U+0000 to U+00FF, one byte each
/// (Latin-1); a wide string those from U+0000 to U+FFFF, one UTF-16LE code
/// unit each. This is the rule problem P4052 applies to a string literal, so
/// a value stores what assigning the literal of the same text stores. Only
/// the length differs: a value longer than the capacity is refused, not cut.
fn encode_string(
    text: &str,
    char_width: CharWidth,
    capacity: u16,
) -> Result<EncodedString, EncodeError> {
    let mut bytes = Vec::with_capacity(text.len() * char_width.as_usize());
    for (position, character) in text.chars().enumerate() {
        let not_representable = EncodeError::CharacterNotRepresentable {
            character,
            position,
        };
        match char_width {
            CharWidth::Narrow => {
                bytes.push(u8::try_from(character).map_err(|_| not_representable)?)
            }
            CharWidth::Wide => {
                let unit = u16::try_from(character).map_err(|_| not_representable)?;
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
        }
    }
    let length = bytes.len() / char_width.as_usize();
    if length > usize::from(capacity) {
        return Err(EncodeError::TooLong { capacity, length });
    }
    Ok(EncodedString { char_width, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::String;
    use time::macros::{date, datetime, time};

    /// Encodes `value` as a variable of `value_type` holds it in its slot.
    fn slot(value_type: ValueType, value: Value) -> Result<u64, EncodeError> {
        match value_type.encode(&value)? {
            Encoded::Slot(slot) => Ok(slot.as_u64()),
            Encoded::String(_) => panic!("{value_type:?} is held in its slot"),
        }
    }

    /// Encodes `text` as a string of `value_type`, as its code units' bytes.
    fn content(value_type: ValueType, text: &str) -> Result<(CharWidth, Vec<u8>), EncodeError> {
        match value_type.encode(&Value::String(String::from(text)))? {
            Encoded::String(encoded) => {
                let string = encoded.as_string_ref();
                Ok((string.char_width(), string.bytes().to_vec()))
            }
            Encoded::Slot(_) => panic!("{value_type:?} is held in the data region"),
        }
    }

    #[test]
    fn encode_when_bool_then_one_or_zero() {
        assert_eq!(slot(ValueType::Bool, Value::Bool(true)), Ok(1));
        assert_eq!(slot(ValueType::Bool, Value::Bool(false)), Ok(0));
    }

    #[test]
    fn encode_when_signed_integer_in_range_then_sign_extended() {
        assert_eq!(slot(ValueType::Sint, Value::Int(-5)), Ok(-5i64 as u64));
        assert_eq!(
            slot(ValueType::Int, Value::Int(-32768)),
            Ok(-32768i64 as u64)
        );
        assert_eq!(slot(ValueType::Dint, Value::Int(-1)), Ok(u64::MAX));
        assert_eq!(
            slot(ValueType::Lint, Value::Int(i64::MIN.into())),
            Ok(i64::MIN as u64)
        );
    }

    #[test]
    fn encode_when_unsigned_integer_in_range_then_held_as_vm_holds_it() {
        assert_eq!(slot(ValueType::Usint, Value::Int(255)), Ok(255));
        assert_eq!(slot(ValueType::Uint, Value::Int(65535)), Ok(65535));
        assert_eq!(
            slot(ValueType::Udint, Value::Int(4_294_967_295)),
            Ok(u64::MAX)
        );
        assert_eq!(
            slot(ValueType::Ulint, Value::Int(u64::MAX.into())),
            Ok(u64::MAX)
        );
    }

    #[test]
    fn encode_when_integer_outside_range_then_out_of_range() {
        let cases = [
            (ValueType::Sint, 128),
            (ValueType::Sint, -129),
            (ValueType::Int, 32768),
            (ValueType::Dint, i128::from(i32::MAX) + 1),
            (ValueType::Lint, i128::from(i64::MIN) - 1),
            (ValueType::Usint, -1),
            (ValueType::Usint, 256),
            (ValueType::Uint, 65536),
            (ValueType::Udint, 4_294_967_296),
            (ValueType::Ulint, -1),
            (ValueType::Ulint, i128::from(u64::MAX) + 1),
        ];
        for (value_type, value) in cases {
            assert_eq!(
                slot(value_type, Value::Int(value)),
                Err(EncodeError::OutOfRange),
                "{value_type:?} {value}"
            );
        }
    }

    #[test]
    fn encode_when_bits_fit_width_then_held_as_vm_holds_them() {
        assert_eq!(slot(ValueType::Byte, Value::Bits(0xAB)), Ok(0xAB));
        assert_eq!(slot(ValueType::Word, Value::Bits(0xABCD)), Ok(0xABCD));
        assert_eq!(
            slot(ValueType::Dword, Value::Bits(0x8000_0000)),
            Ok(0xFFFF_FFFF_8000_0000)
        );
        assert_eq!(slot(ValueType::Lword, Value::Bits(u64::MAX)), Ok(u64::MAX));
    }

    #[test]
    fn encode_when_bits_wider_than_type_then_out_of_range() {
        assert_eq!(
            slot(ValueType::Byte, Value::Bits(0x100)),
            Err(EncodeError::OutOfRange)
        );
        assert_eq!(
            slot(ValueType::Word, Value::Bits(0x1_0000)),
            Err(EncodeError::OutOfRange)
        );
        assert_eq!(
            slot(ValueType::Dword, Value::Bits(0x1_0000_0000)),
            Err(EncodeError::OutOfRange)
        );
    }

    #[test]
    fn encode_when_lreal_then_its_bits() {
        assert_eq!(
            slot(ValueType::Lreal, Value::Real(1.1)),
            Ok(1.1f64.to_bits())
        );
    }

    #[test]
    fn encode_when_real_then_rounded_to_nearest_real() {
        assert_eq!(
            slot(ValueType::Real, Value::Real(1.1)),
            Ok(u64::from(1.1f32.to_bits()))
        );
        assert_eq!(
            slot(ValueType::Real, Value::Real(f64::INFINITY)),
            Ok(u64::from(f32::INFINITY.to_bits()))
        );
    }

    #[test]
    fn encode_when_real_beyond_range_then_out_of_range() {
        assert_eq!(
            slot(ValueType::Real, Value::Real(1e39)),
            Err(EncodeError::OutOfRange)
        );
        assert_eq!(
            slot(ValueType::Real, Value::Real(-1e39)),
            Err(EncodeError::OutOfRange)
        );
    }

    #[test]
    fn encode_when_duration_then_count_in_its_unit() {
        assert_eq!(
            slot(ValueType::Time, Value::Duration(-1_500_000_000)),
            Ok(-1500i64 as u64)
        );
        assert_eq!(
            slot(ValueType::Ltime, Value::Duration(i128::from(i64::MAX))),
            Ok(i64::MAX as u64)
        );
        assert_eq!(slot(ValueType::Ltime, Value::Duration(-1)), Ok(u64::MAX));
        assert_eq!(
            slot(
                ValueType::LtimeUnsigned,
                Value::Duration(i128::from(u64::MAX))
            ),
            Ok(u64::MAX)
        );
    }

    #[test]
    fn encode_when_duration_finer_than_millisecond_or_beyond_range_then_out_of_range() {
        assert_eq!(
            slot(ValueType::Time, Value::Duration(1)),
            Err(EncodeError::OutOfRange)
        );
        assert_eq!(
            slot(
                ValueType::Time,
                Value::Duration((i128::from(i32::MAX) + 1) * 1_000_000)
            ),
            Err(EncodeError::OutOfRange)
        );
        assert_eq!(
            slot(ValueType::Ltime, Value::Duration(i128::from(i64::MAX) + 1)),
            Err(EncodeError::OutOfRange)
        );
        assert_eq!(
            slot(ValueType::LtimeUnsigned, Value::Duration(-1)),
            Err(EncodeError::OutOfRange)
        );
    }

    #[test]
    fn encode_when_value_of_other_kind_then_type_mismatch() {
        let cases = [
            (ValueType::Bool, Value::Int(1)),
            (ValueType::Byte, Value::Int(255)),
            (ValueType::Int, Value::Bits(1)),
            (ValueType::Real, Value::Int(1)),
            (ValueType::Time, Value::Int(1)),
            (ValueType::Dint, Value::String(String::from("1"))),
            (ValueType::String { capacity: 10 }, Value::Int(1)),
        ];
        for (value_type, value) in cases {
            assert_eq!(
                value_type.encode(&value),
                Err(EncodeError::TypeMismatch),
                "{value_type:?} {value:?}"
            );
        }
    }

    #[test]
    fn encode_when_string_of_latin1_characters_then_one_byte_each() {
        assert_eq!(
            content(ValueType::String { capacity: 10 }, "A°ÿ"),
            Ok((CharWidth::Narrow, std::vec![0x41, 0xB0, 0xFF]))
        );
    }

    #[test]
    fn encode_when_wstring_then_utf16le_code_units() {
        assert_eq!(
            content(ValueType::WString { capacity: 10 }, "A等"),
            Ok((CharWidth::Wide, std::vec![0x41, 0x00, 0x49, 0x7B]))
        );
    }

    #[test]
    fn encode_when_string_character_above_latin1_then_not_representable() {
        assert_eq!(
            content(ValueType::String { capacity: 10 }, "ab等"),
            Err(EncodeError::CharacterNotRepresentable {
                character: '等',
                position: 2
            })
        );
    }

    #[test]
    fn encode_when_wstring_character_above_basic_plane_then_not_representable() {
        assert_eq!(
            content(ValueType::WString { capacity: 10 }, "😀"),
            Err(EncodeError::CharacterNotRepresentable {
                character: '😀',
                position: 0
            })
        );
    }

    #[test]
    fn encode_when_string_fills_capacity_then_encoded() {
        assert!(content(ValueType::String { capacity: 3 }, "abc").is_ok());
        assert!(content(ValueType::WString { capacity: 0 }, "").is_ok());
    }

    #[test]
    fn encode_when_string_longer_than_capacity_then_too_long() {
        assert_eq!(
            content(ValueType::String { capacity: 3 }, "abcd"),
            Err(EncodeError::TooLong {
                capacity: 3,
                length: 4
            })
        );
        assert_eq!(
            content(ValueType::WString { capacity: 1 }, "等等"),
            Err(EncodeError::TooLong {
                capacity: 1,
                length: 2
            })
        );
    }

    #[test]
    fn encode_when_slot_value_then_decodes_to_same_value() {
        let cases = [
            (ValueType::Sint, Value::Int(-128)),
            (ValueType::Udint, Value::Int(4_000_000_000)),
            (ValueType::Dword, Value::Bits(0xDEAD_BEEF)),
            (ValueType::Real, Value::Real(f64::from(0.1f32))),
            (ValueType::Time, Value::Duration(-2_000_000)),
            (ValueType::Date, Value::Date(date!(2106 - 02 - 07))),
            (ValueType::Ldate, Value::Date(date!(9999 - 12 - 31))),
            (ValueType::TimeOfDay, Value::TimeOfDay(time!(23:59:59.999))),
            (ValueType::LtimeOfDay, Value::TimeOfDay(time!(0:00:00.001))),
            (
                ValueType::DateAndTime,
                Value::DateAndTime(datetime!(2106-02-07 06:28:15)),
            ),
            (
                ValueType::LdateAndTime,
                Value::DateAndTime(datetime!(9999-12-31 23:59:59)),
            ),
        ];
        for (value_type, value) in cases {
            let Ok(Encoded::Slot(encoded)) = value_type.encode(&value) else {
                panic!("{value_type:?} {value:?} encodes to a slot");
            };
            assert_eq!(value_type.decode_slot(encoded), Ok(value));
        }
    }

    #[test]
    fn encode_when_calendar_value_then_count_since_epoch_or_midnight() {
        assert_eq!(
            slot(ValueType::Date, Value::Date(date!(2024 - 01 - 15))),
            Ok(1_705_276_800)
        );
        assert_eq!(
            slot(ValueType::TimeOfDay, Value::TimeOfDay(time!(14:30))),
            Ok(52_200_000)
        );
        assert_eq!(
            slot(
                ValueType::LdateAndTime,
                Value::DateAndTime(datetime!(2024-01-15 14:30))
            ),
            Ok(1_705_329_000)
        );
    }

    #[test]
    fn encode_when_32_bit_calendar_value_past_2038_then_sign_extended() {
        assert_eq!(
            slot(ValueType::Date, Value::Date(date!(2099 - 12 - 31))),
            Ok(0xFFFF_FFFF_F485_0580)
        );
    }

    #[test]
    fn encode_when_calendar_value_outside_type_then_out_of_range() {
        let cases = [
            (ValueType::Date, Value::Date(date!(1969 - 12 - 31))),
            (ValueType::Date, Value::Date(date!(2106 - 02 - 08))),
            (ValueType::Ldate, Value::Date(date!(1969 - 12 - 31))),
            (ValueType::TimeOfDay, Value::TimeOfDay(time!(0:00:00.000_1))),
            (
                ValueType::LtimeOfDay,
                Value::TimeOfDay(time!(0:00:00.000_000_001)),
            ),
            (
                ValueType::DateAndTime,
                Value::DateAndTime(datetime!(2106-02-07 06:28:16)),
            ),
            (
                ValueType::LdateAndTime,
                Value::DateAndTime(datetime!(2024-01-15 14:30:00.001)),
            ),
            (
                ValueType::LdateAndTime,
                Value::DateAndTime(datetime!(1969-12-31 23:59:59)),
            ),
        ];
        for (value_type, value) in cases {
            assert_eq!(
                value_type.encode(&value),
                Err(EncodeError::OutOfRange),
                "{value_type:?} {value:?}"
            );
        }
    }

    #[test]
    fn encode_when_calendar_value_of_other_kind_then_type_mismatch() {
        assert_eq!(
            ValueType::TimeOfDay.encode(&Value::Date(date!(2024 - 01 - 15))),
            Err(EncodeError::TypeMismatch)
        );
        assert_eq!(
            ValueType::Date.encode(&Value::Int(0)),
            Err(EncodeError::TypeMismatch)
        );
    }

    #[test]
    fn encode_when_enumerated_type_alone_then_needs_members() {
        assert_eq!(
            ValueType::Enumerated.encode(&Value::Enumerated(String::from("RED"))),
            Err(EncodeError::NeedsMembers)
        );
    }
}
