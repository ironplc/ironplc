//! How a variable's value is stored in the I/O image OIP reads and writes.
//!
//! Each [`Encoding`] is the layout OIP's controller module interface defines
//! for one IEC type, little-endian (`specs/design/oip-controller-module.md`
//! §5). The manifest writer and the module both take a variable's encoding,
//! size and type name from here, so the two never disagree.

use ironplc_vm_variables::time::{Date, Duration, PrimitiveDateTime, Time};
use ironplc_vm_variables::{Value, ValueType};

/// The layout of one variable in the I/O image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Encoding {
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
    Date,
    Ldate,
    TimeOfDay,
    LtimeOfDay,
    DateAndTime,
    LdateAndTime,
    /// An enumeration, as the number its storage holds for the member
    /// (a `DINT` in the manifest).
    Enumerated,
    /// A `STRING`, as UTF-8 in OIP's `length` form: a 16-bit byte count, then
    /// room for `length` bytes.
    String {
        length: u16,
    },
    /// A `WSTRING`, as UTF-16 in OIP's `length` form: a 16-bit count of code
    /// units, then room for `length` units.
    WString {
        length: u16,
    },
}

const CODE_ENUMERATED: u8 = 23;
const CODE_STRING: u8 = 24;
const CODE_WSTRING: u8 = 25;

/// Every encoding of a fixed size but an enumeration, in the order of their codes in the payload.
const ALL: [Encoding; 23] = [
    Encoding::Bool,
    Encoding::Sint,
    Encoding::Int,
    Encoding::Dint,
    Encoding::Lint,
    Encoding::Usint,
    Encoding::Uint,
    Encoding::Udint,
    Encoding::Ulint,
    Encoding::Byte,
    Encoding::Word,
    Encoding::Dword,
    Encoding::Lword,
    Encoding::Real,
    Encoding::Lreal,
    Encoding::Time,
    Encoding::Ltime,
    Encoding::Date,
    Encoding::Ldate,
    Encoding::TimeOfDay,
    Encoding::LtimeOfDay,
    Encoding::DateAndTime,
    Encoding::LdateAndTime,
];

/// The longest `length` OIP takes for a string.
pub const MAX_STRING_LENGTH: u16 = 32_767;

/// Why a string variable cannot be listed: OIP's `length` would exceed
/// [`MAX_STRING_LENGTH`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringTooLong;

/// Why bytes in the image hold no value of the variable's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfRange;

/// Why a value read from the VM cannot be stored in the image.
#[derive(Clone, Debug, PartialEq)]
pub struct NotEncodable(pub Value);

impl Encoding {
    /// The encoding for a variable the VM reads as `value_type`, `Ok(None)`
    /// for a type OIP output does not list, or [`StringTooLong`].
    ///
    /// A `STRING` holds one byte per character from U+0000 to U+00FF, which
    /// UTF-8 writes in at most two bytes, so its `length` is twice its
    /// capacity and every value the program holds fits. A `WSTRING` holds
    /// characters from U+0000 to U+FFFF, one UTF-16 unit each, so its
    /// `length` is its capacity.
    pub fn for_value_type(value_type: &ValueType) -> Result<Option<Encoding>, StringTooLong> {
        let length = |units: u32| {
            u16::try_from(units)
                .ok()
                .filter(|l| *l <= MAX_STRING_LENGTH)
                .ok_or(StringTooLong)
        };
        Ok(Some(match value_type {
            ValueType::Bool => Encoding::Bool,
            ValueType::Sint => Encoding::Sint,
            ValueType::Int => Encoding::Int,
            ValueType::Dint => Encoding::Dint,
            ValueType::Lint => Encoding::Lint,
            ValueType::Usint => Encoding::Usint,
            ValueType::Uint => Encoding::Uint,
            ValueType::Udint => Encoding::Udint,
            ValueType::Ulint => Encoding::Ulint,
            ValueType::Byte => Encoding::Byte,
            ValueType::Word => Encoding::Word,
            ValueType::Dword => Encoding::Dword,
            ValueType::Lword => Encoding::Lword,
            ValueType::Real => Encoding::Real,
            ValueType::Lreal => Encoding::Lreal,
            ValueType::Time => Encoding::Time,
            ValueType::Ltime => Encoding::Ltime,
            ValueType::Date => Encoding::Date,
            ValueType::Ldate => Encoding::Ldate,
            ValueType::TimeOfDay => Encoding::TimeOfDay,
            ValueType::LtimeOfDay => Encoding::LtimeOfDay,
            ValueType::DateAndTime => Encoding::DateAndTime,
            ValueType::LdateAndTime => Encoding::LdateAndTime,
            ValueType::Enumerated => Encoding::Enumerated,
            ValueType::String { capacity } => Encoding::String {
                length: length(u32::from(*capacity) * 2)?,
            },
            ValueType::WString { capacity } => Encoding::WString {
                length: length(u32::from(*capacity))?,
            },
            _ => return Ok(None),
        }))
    }

    /// The encoding's code and length in the payload; the length is 0 for
    /// an encoding that is not a string.
    pub fn code(self) -> (u8, u16) {
        match self {
            Encoding::Enumerated => (CODE_ENUMERATED, 0),
            Encoding::String { length } => (CODE_STRING, length),
            Encoding::WString { length } => (CODE_WSTRING, length),
            // `ALL` holds every other variant, so the search always finds
            // it, and it has fewer than 256 entries.
            fixed => (ALL.iter().position(|e| *e == fixed).unwrap_or(0) as u8, 0),
        }
    }

    /// The encoding whose code and length are `code` and `length`, or `None`
    /// for a code this version does not know.
    pub fn from_code(code: u8, length: u16) -> Option<Encoding> {
        match code {
            CODE_ENUMERATED => Some(Encoding::Enumerated),
            CODE_STRING => Some(Encoding::String { length }),
            CODE_WSTRING => Some(Encoding::WString { length }),
            _ => ALL.get(usize::from(code)).copied(),
        }
    }

    /// The number of bytes the value takes in the image.
    pub fn size(self) -> usize {
        match self {
            Encoding::Bool | Encoding::Sint | Encoding::Usint | Encoding::Byte => 1,
            Encoding::Int | Encoding::Uint | Encoding::Word => 2,
            Encoding::Dint
            | Encoding::Udint
            | Encoding::Dword
            | Encoding::Real
            | Encoding::Enumerated
            | Encoding::Time
            | Encoding::TimeOfDay => 4,
            Encoding::String { length } => 2 + usize::from(length),
            Encoding::WString { length } => 2 + 2 * usize::from(length),
            _ => 8,
        }
    }

    /// What a variable's address in the image is a multiple of: its size,
    /// or 2 for a string, whose count is a 16-bit integer.
    pub fn alignment(self) -> usize {
        match self {
            Encoding::String { .. } | Encoding::WString { .. } => 2,
            other => other.size(),
        }
    }

    /// The `unit` the manifest declares, for a time or date type: the unit
    /// the VM holds the type in, so every value OIP can write is one the VM
    /// holds exactly (`specs/design/oip-controller-module.md` §5).
    pub fn unit(self) -> Option<&'static str> {
        match self {
            Encoding::Time | Encoding::Ltime | Encoding::TimeOfDay | Encoding::LtimeOfDay => {
                Some("ms")
            }
            Encoding::Date | Encoding::Ldate => Some("d"),
            Encoding::DateAndTime | Encoding::LdateAndTime => Some("s"),
            _ => None,
        }
    }

    /// The `length` the manifest declares, for a string.
    pub fn length(self) -> Option<u16> {
        match self {
            Encoding::String { length } | Encoding::WString { length } => Some(length),
            _ => None,
        }
    }

    /// The type's name as OIP's manifest spells it.
    pub fn type_name(self) -> &'static str {
        match self {
            Encoding::Bool => "BOOL",
            Encoding::Sint => "SINT",
            Encoding::Int => "INT",
            Encoding::Dint => "DINT",
            Encoding::Lint => "LINT",
            Encoding::Usint => "USINT",
            Encoding::Uint => "UINT",
            Encoding::Udint => "UDINT",
            Encoding::Ulint => "ULINT",
            Encoding::Byte => "BYTE",
            Encoding::Word => "WORD",
            Encoding::Dword => "DWORD",
            Encoding::Lword => "LWORD",
            Encoding::Real => "REAL",
            Encoding::Lreal => "LREAL",
            Encoding::Time => "TIME",
            Encoding::Ltime => "LTIME",
            Encoding::Date => "DATE",
            Encoding::Ldate => "LDATE",
            Encoding::TimeOfDay => "TOD",
            Encoding::LtimeOfDay => "LTOD",
            Encoding::DateAndTime => "DT",
            Encoding::LdateAndTime => "LDT",
            Encoding::Enumerated => "DINT",
            Encoding::String { .. } => "STRING",
            Encoding::WString { .. } => "WSTRING",
        }
    }

    /// Writes `value` into `out`, which holds [`size`](Self::size) bytes.
    ///
    /// An enumeration takes the member's number as `Value::Int`. A string
    /// fills the room after its text with zeros, so the same value always
    /// gives the same bytes.
    pub fn encode(self, value: &Value, out: &mut [u8]) -> Result<(), NotEncodable> {
        let not_encodable = || NotEncodable(value.clone());
        match (self, value) {
            (Encoding::String { length }, Value::String(text)) => {
                return write_counted(out, text.as_bytes(), length).ok_or_else(not_encodable);
            }
            (Encoding::WString { length }, Value::String(text)) => {
                let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
                if units.len() / 2 > usize::from(length) {
                    return Err(not_encodable());
                }
                let count = u16::try_from(units.len() / 2).map_err(|_| not_encodable())?;
                out[..2].copy_from_slice(&count.to_le_bytes());
                out[2..2 + units.len()].copy_from_slice(&units);
                out[2 + units.len()..self.size()].fill(0);
                return Ok(());
            }
            _ => {}
        }
        let bits: u64 = match (self, value) {
            (Encoding::Enumerated, Value::Int(i)) => {
                i32::try_from(*i).map_err(|_| not_encodable())? as u32 as u64
            }
            (Encoding::Bool, Value::Bool(b)) => u64::from(*b),
            (
                Encoding::Sint
                | Encoding::Int
                | Encoding::Dint
                | Encoding::Lint
                | Encoding::Usint
                | Encoding::Uint
                | Encoding::Udint
                | Encoding::Ulint,
                Value::Int(i),
            ) => *i as u64,
            (
                Encoding::Byte | Encoding::Word | Encoding::Dword | Encoding::Lword,
                Value::Bits(b),
            ) => *b,
            (Encoding::Real, Value::Real(r)) => u64::from((*r as f32).to_bits()),
            (Encoding::Lreal, Value::Real(r)) => r.to_bits(),
            (Encoding::Time | Encoding::Ltime, Value::Duration(ns)) => self
                .fit(exact(*ns, NANOS_PER_MILLI))
                .ok_or_else(not_encodable)?,
            (Encoding::Date | Encoding::Ldate, Value::Date(d)) => self
                .fit(Some(i128::from((*d - epoch().date()).whole_days())))
                .ok_or_else(not_encodable)?,
            (Encoding::TimeOfDay | Encoding::LtimeOfDay, Value::TimeOfDay(t)) => {
                let since_midnight = (*t - Time::MIDNIGHT).whole_nanoseconds();
                self.fit(exact(since_midnight, NANOS_PER_MILLI))
                    .ok_or_else(not_encodable)?
            }
            (Encoding::DateAndTime | Encoding::LdateAndTime, Value::DateAndTime(dt)) => {
                let since_epoch = (*dt - epoch()).whole_nanoseconds();
                self.fit(exact(since_epoch, NANOS_PER_SECOND))
                    .ok_or_else(not_encodable)?
            }
            _ => return Err(NotEncodable(value.clone())),
        };
        let size = self.size();
        out[..size].copy_from_slice(&bits.to_le_bytes()[..size]);
        Ok(())
    }

    /// The value `bytes`, which hold [`size`](Self::size) bytes, encode.
    ///
    /// A `BOOL` byte other than 0 is `TRUE` (REQ-OIP-oip-module-014).
    pub fn decode(self, bytes: &[u8]) -> Result<Value, OutOfRange> {
        match self {
            Encoding::String { length } => {
                let text = read_counted(bytes, length, 1)?;
                return core::str::from_utf8(text)
                    .map(|t| Value::String(t.to_string()))
                    .map_err(|_| OutOfRange);
            }
            Encoding::WString { length } => {
                let units: Vec<u16> = read_counted(bytes, length, 2)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes(*pair))
                    .collect();
                return String::from_utf16(&units)
                    .map(Value::String)
                    .map_err(|_| OutOfRange);
            }
            _ => {}
        }
        let size = self.size();
        let mut buf = [0u8; MAX_FIXED_SIZE];
        buf[..size].copy_from_slice(&bytes[..size]);
        let raw = u64::from_le_bytes(buf);
        let signed = |bits: u32| -> i128 {
            let shift = 64 - bits;
            i128::from(((raw << shift) as i64) >> shift)
        };
        Ok(match self {
            Encoding::Bool => Value::Bool(raw != 0),
            Encoding::Sint => Value::Int(signed(8)),
            Encoding::Int => Value::Int(signed(16)),
            Encoding::Dint | Encoding::Enumerated => Value::Int(signed(32)),
            Encoding::Lint => Value::Int(signed(64)),
            Encoding::Usint | Encoding::Uint | Encoding::Udint | Encoding::Ulint => {
                Value::Int(i128::from(raw))
            }
            Encoding::Byte | Encoding::Word | Encoding::Dword | Encoding::Lword => Value::Bits(raw),
            Encoding::Real => Value::Real(f64::from(f32::from_bits(raw as u32))),
            Encoding::Lreal => Value::Real(f64::from_bits(raw)),
            Encoding::Time => Value::Duration(signed(32) * NANOS_PER_MILLI),
            Encoding::Ltime => Value::Duration(signed(64) * NANOS_PER_MILLI),
            Encoding::Date | Encoding::Ldate => {
                let days = i64::try_from(signed(64)).map_err(|_| OutOfRange)?;
                let at = epoch()
                    .date()
                    .checked_add(Duration::days(days))
                    .ok_or(OutOfRange)?;
                Value::Date(at)
            }
            Encoding::TimeOfDay | Encoding::LtimeOfDay => {
                let bits = if self == Encoding::TimeOfDay { 32 } else { 64 };
                let ms = signed(bits);
                if !(0..MILLIS_PER_DAY).contains(&ms) {
                    return Err(OutOfRange);
                }
                let ms = i64::try_from(ms).map_err(|_| OutOfRange)?;
                Value::TimeOfDay(Time::MIDNIGHT + Duration::milliseconds(ms))
            }
            Encoding::DateAndTime | Encoding::LdateAndTime => {
                let seconds = i64::try_from(signed(64)).map_err(|_| OutOfRange)?;
                Value::DateAndTime(
                    epoch()
                        .checked_add(Duration::seconds(seconds))
                        .ok_or(OutOfRange)?,
                )
            }
            Encoding::String { .. } | Encoding::WString { .. } => return Err(OutOfRange),
        })
    }
}

/// The largest fixed size of any encoding but a string.
const MAX_FIXED_SIZE: usize = 8;

/// Writes `text` as a 16-bit count and its bytes, then zeros to the end of
/// `out`; `None` when it holds more than `length` bytes.
fn write_counted(out: &mut [u8], text: &[u8], length: u16) -> Option<()> {
    if text.len() > usize::from(length) {
        return None;
    }
    let count = u16::try_from(text.len()).ok()?;
    out[..2].copy_from_slice(&count.to_le_bytes());
    out[2..2 + text.len()].copy_from_slice(text);
    out[2 + text.len()..2 + usize::from(length)].fill(0);
    Some(())
}

/// The text after a 16-bit count of units of `unit` bytes each, which may be
/// at most `length`.
fn read_counted(bytes: &[u8], length: u16, unit: usize) -> Result<&[u8], OutOfRange> {
    let count = u16::from_le_bytes([bytes[0], bytes[1]]);
    if count > length {
        return Err(OutOfRange);
    }
    bytes
        .get(2..2 + usize::from(count) * unit)
        .ok_or(OutOfRange)
}

const NANOS_PER_MILLI: i128 = 1_000_000;
const NANOS_PER_SECOND: i128 = 1_000_000_000;
const MILLIS_PER_DAY: i128 = 86_400_000;

/// `nanos` in units of `per` nanoseconds, or `None` when it is not a whole
/// number of them.
fn exact(nanos: i128, per: i128) -> Option<i128> {
    (nanos % per == 0).then_some(nanos / per)
}

/// 1970-01-01 00:00, the origin of OIP's dates.
fn epoch() -> PrimitiveDateTime {
    // A valid constant date; the fallback is never taken.
    Date::from_ordinal_date(1970, 1)
        .unwrap_or(Date::MIN)
        .midnight()
}

impl Encoding {
    /// `value` as the bits of a signed integer of this encoding's size, or
    /// `None` when it is absent or does not fit.
    fn fit(self, value: Option<i128>) -> Option<u64> {
        let value = value?;
        let fits = match self.size() {
            4 => i32::try_from(value).is_ok(),
            _ => i64::try_from(value).is_ok(),
        };
        fits.then_some(value as i64 as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spec_test_macro::spec_test;
    use time::macros::{date, datetime, time};

    fn round_trip(encoding: Encoding, value: Value) {
        let mut bytes = [0u8; 64];
        encoding.encode(&value, &mut bytes).unwrap();
        assert_eq!(encoding.decode(&bytes).unwrap(), value, "{encoding:?}");
    }

    #[spec_test(REQ_OIP_oip_module_060)]
    fn encode_when_each_type_then_decode_gives_back_value() {
        round_trip(Encoding::Bool, Value::Bool(true));
        round_trip(Encoding::Sint, Value::Int(-128));
        round_trip(Encoding::Int, Value::Int(-2));
        round_trip(Encoding::Dint, Value::Int(-70_000));
        round_trip(Encoding::Lint, Value::Int(i128::from(i64::MIN)));
        round_trip(Encoding::Usint, Value::Int(255));
        round_trip(Encoding::Uint, Value::Int(65_535));
        round_trip(Encoding::Udint, Value::Int(4_000_000_000));
        round_trip(Encoding::Ulint, Value::Int(i128::from(u64::MAX)));
        round_trip(Encoding::Byte, Value::Bits(0xA5));
        round_trip(Encoding::Word, Value::Bits(0xBEEF));
        round_trip(Encoding::Dword, Value::Bits(0xDEAD_BEEF));
        round_trip(Encoding::Lword, Value::Bits(u64::MAX));
        round_trip(Encoding::Real, Value::Real(1.5));
        round_trip(Encoding::Lreal, Value::Real(-0.1));
        round_trip(Encoding::Time, Value::Duration(-1_500_000_000));
        round_trip(Encoding::Ltime, Value::Duration(7_000_000));
        round_trip(Encoding::Date, Value::Date(date!(2026 - 12 - 21)));
        round_trip(Encoding::TimeOfDay, Value::TimeOfDay(time!(13:45:01.5)));
        round_trip(
            Encoding::DateAndTime,
            Value::DateAndTime(datetime!(1969-07-20 20:17:40)),
        );
    }

    #[spec_test(REQ_OIP_oip_module_060)]
    fn encode_when_int_then_little_endian_twos_complement() {
        let mut bytes = [0u8; 64];
        Encoding::Int.encode(&Value::Int(-2), &mut bytes).unwrap();
        assert_eq!(&bytes[..2], &[0xFE, 0xFF]);
    }

    #[spec_test(REQ_OIP_oip_module_060)]
    fn encode_when_time_then_signed_milliseconds_in_four_bytes() {
        let mut bytes = [0u8; 4];
        Encoding::Time
            .encode(&Value::Duration(-10_000_000), &mut bytes)
            .unwrap();
        assert_eq!(bytes, (-10i32).to_le_bytes());
    }

    #[spec_test(REQ_OIP_oip_module_060)]
    fn encode_when_date_then_days_since_epoch() {
        let mut bytes = [0u8; 8];
        Encoding::Date
            .encode(&Value::Date(date!(1970 - 01 - 03)), &mut bytes)
            .unwrap();
        assert_eq!(bytes, 2i64.to_le_bytes());
    }

    #[spec_test(REQ_OIP_oip_module_060)]
    fn encode_when_date_and_time_then_seconds_since_epoch() {
        let mut bytes = [0u8; 8];
        Encoding::DateAndTime
            .encode(
                &Value::DateAndTime(datetime!(1970-01-01 00:01:05)),
                &mut bytes,
            )
            .unwrap();
        assert_eq!(bytes, 65i64.to_le_bytes());
    }

    #[spec_test(REQ_OIP_oip_module_060)]
    fn encode_when_time_of_day_then_milliseconds_since_midnight() {
        let mut bytes = [0u8; 4];
        Encoding::TimeOfDay
            .encode(&Value::TimeOfDay(time!(00:00:01.5)), &mut bytes)
            .unwrap();
        assert_eq!(bytes, 1500i32.to_le_bytes());
    }

    #[test]
    fn encode_when_time_not_whole_milliseconds_then_not_encodable() {
        let mut bytes = [0u8; 4];
        assert!(Encoding::Time
            .encode(&Value::Duration(1), &mut bytes)
            .is_err());
    }

    #[test]
    fn unit_when_time_and_date_types_then_units_the_vm_holds() {
        assert_eq!(Encoding::Time.unit(), Some("ms"));
        assert_eq!(Encoding::LtimeOfDay.unit(), Some("ms"));
        assert_eq!(Encoding::Ldate.unit(), Some("d"));
        assert_eq!(Encoding::DateAndTime.unit(), Some("s"));
        assert_eq!(Encoding::Dint.unit(), None);
    }

    #[spec_test(REQ_OIP_oip_module_014)]
    fn decode_when_bool_byte_not_zero_then_true() {
        assert_eq!(Encoding::Bool.decode(&[2]).unwrap(), Value::Bool(true));
        assert_eq!(Encoding::Bool.decode(&[0]).unwrap(), Value::Bool(false));
    }

    #[test]
    fn decode_when_time_of_day_negative_or_past_midnight_then_out_of_range() {
        assert_eq!(
            Encoding::TimeOfDay.decode(&(-1i32).to_le_bytes()),
            Err(OutOfRange)
        );
        assert_eq!(
            Encoding::TimeOfDay.decode(&86_400_000i32.to_le_bytes()),
            Err(OutOfRange)
        );
    }

    #[test]
    fn from_code_when_code_of_each_encoding_then_same_encoding() {
        for encoding in super::ALL {
            let (code, length) = encoding.code();
            assert_eq!(Encoding::from_code(code, length), Some(encoding));
        }
        assert_eq!(Encoding::from_code(200, 0), None);
        for encoding in [
            Encoding::Enumerated,
            Encoding::String { length: 20 },
            Encoding::WString { length: 7 },
        ] {
            let (code, length) = encoding.code();
            assert_eq!(Encoding::from_code(code, length), Some(encoding));
        }
    }

    #[test]
    fn encode_when_value_of_other_kind_then_not_encodable() {
        let mut bytes = [0u8; 64];
        assert!(Encoding::Bool.encode(&Value::Int(1), &mut bytes).is_err());
    }

    #[spec_test(REQ_OIP_oip_module_060)]
    fn encode_when_string_then_byte_count_utf8_and_zero_fill() {
        let encoding = Encoding::String { length: 6 };
        let mut bytes = [0xAAu8; 8];
        encoding
            .encode(&Value::String("é!".into()), &mut bytes)
            .unwrap();
        assert_eq!(bytes, [3, 0, 0xC3, 0xA9, b'!', 0, 0, 0]);
        assert_eq!(encoding.decode(&bytes).unwrap(), Value::String("é!".into()));
    }

    #[spec_test(REQ_OIP_oip_module_060)]
    fn encode_when_wstring_then_unit_count_and_utf16() {
        let encoding = Encoding::WString { length: 3 };
        let mut bytes = [0xAAu8; 8];
        encoding
            .encode(&Value::String("Aé".into()), &mut bytes)
            .unwrap();
        assert_eq!(bytes, [2, 0, b'A', 0, 0xE9, 0, 0, 0]);
        assert_eq!(encoding.decode(&bytes).unwrap(), Value::String("Aé".into()));
    }

    #[spec_test(REQ_OIP_oip_module_060)]
    fn encode_when_enumeration_number_then_dint() {
        let mut bytes = [0u8; 4];
        Encoding::Enumerated
            .encode(&Value::Int(-5), &mut bytes)
            .unwrap();
        assert_eq!(bytes, (-5i32).to_le_bytes());
        assert_eq!(Encoding::Enumerated.decode(&bytes).unwrap(), Value::Int(-5));
    }

    #[test]
    fn encode_when_string_longer_than_length_then_not_encodable() {
        let mut bytes = [0u8; 4];
        assert!(Encoding::String { length: 2 }
            .encode(&Value::String("abc".into()), &mut bytes)
            .is_err());
    }

    #[test]
    fn decode_when_count_past_length_or_bad_utf8_then_out_of_range() {
        assert_eq!(
            Encoding::String { length: 2 }.decode(&[3, 0, b'a', b'b']),
            Err(OutOfRange)
        );
        assert_eq!(
            Encoding::String { length: 2 }.decode(&[1, 0, 0xFF, 0]),
            Err(OutOfRange)
        );
    }

    #[test]
    fn for_value_type_when_string_then_length_twice_capacity() {
        assert_eq!(
            Encoding::for_value_type(&ValueType::String { capacity: 10 }),
            Ok(Some(Encoding::String { length: 20 }))
        );
        assert_eq!(
            Encoding::for_value_type(&ValueType::WString { capacity: 10 }),
            Ok(Some(Encoding::WString { length: 10 }))
        );
        assert_eq!(
            Encoding::for_value_type(&ValueType::String { capacity: 20_000 }),
            Err(StringTooLong)
        );
    }
}
