//! Decoding and encoding the value of an enumeration.
//!
//! An enumeration's slot holds the number of one of its members, as a `DINT`.
//! The value a caller reads and writes is the member's name, so decoding and
//! encoding need the members its type's ENUM_DEF and ENUM_VALUE entries
//! record, which [`ValueType::Enumerated`](super::ValueType::Enumerated) does
//! not carry (`specs/design/vm-variable-access.md` §1.2).

use super::encode::{EncodeError, Encoded};
use super::value::{DecodeError, Value};
use crate::debug_section::EnumDefEntry;
use crate::Slot;

impl EnumDefEntry {
    /// Decodes a slot holding a value of this enumeration: the name of the
    /// member that holds it, as the debug section records it, in upper case.
    ///
    /// When two members hold the value, the one declared first names it
    /// (REQ-VA-vm-variables-025). [`DecodeError::NoValue`] when none does.
    pub fn decode_slot(&self, slot: Slot) -> Result<Value, DecodeError> {
        let held = slot.as_i32();
        self.ordinals
            .iter()
            .zip(&self.values)
            .find(|(ordinal, _)| **ordinal == held)
            .map(|(_, name)| Value::Enumerated(name.clone()))
            .ok_or(DecodeError::NoValue)
    }

    /// Encodes the member `value` names, matched without regard to case as
    /// IEC identifiers are, as a variable of this enumeration holds it.
    ///
    /// [`EncodeError::OutOfRange`] for a name that is not one of its members,
    /// and [`EncodeError::TypeMismatch`] for a value that is not a name.
    pub fn encode(&self, value: &Value) -> Result<Encoded, EncodeError> {
        let Value::Enumerated(name) = value else {
            return Err(EncodeError::TypeMismatch);
        };
        self.values
            .iter()
            .zip(&self.ordinals)
            .find(|(member, _)| member.eq_ignore_ascii_case(name))
            .map(|(_, ordinal)| Encoded::Slot(Slot::from_i32(*ordinal)))
            .ok_or(EncodeError::OutOfRange)
    }
}

#[cfg(test)]
mod tests {
    use std::string::String;
    use std::vec;

    use super::*;

    /// `TYPE COLOUR : (RED, GREEN, BLUE)`, whose members hold their positions.
    fn colour() -> EnumDefEntry {
        EnumDefEntry::positional("COLOUR", vec!["RED".into(), "GREEN".into(), "BLUE".into()])
    }

    /// `TYPE LEVEL : (LOW := 1, ALSO_LOW := 1, HIGH := 5)`.
    fn level() -> EnumDefEntry {
        EnumDefEntry {
            type_name: "LEVEL".into(),
            values: vec!["LOW".into(), "ALSO_LOW".into(), "HIGH".into()],
            ordinals: vec![1, 1, 5],
        }
    }

    fn name(text: &str) -> Value {
        Value::Enumerated(String::from(text))
    }

    #[test]
    fn decode_slot_when_member_holds_value_then_its_name() {
        assert_eq!(colour().decode_slot(Slot::from_i32(2)), Ok(name("BLUE")));
        assert_eq!(level().decode_slot(Slot::from_i32(5)), Ok(name("HIGH")));
    }

    #[test]
    fn decode_slot_when_two_members_hold_value_then_first_declared() {
        assert_eq!(level().decode_slot(Slot::from_i32(1)), Ok(name("LOW")));
    }

    #[test]
    fn decode_slot_when_no_member_holds_value_then_no_value() {
        assert_eq!(
            colour().decode_slot(Slot::from_i32(3)),
            Err(DecodeError::NoValue)
        );
        assert_eq!(
            level().decode_slot(Slot::from_i32(0)),
            Err(DecodeError::NoValue)
        );
    }

    #[test]
    fn encode_when_member_name_in_any_case_then_value_it_holds() {
        assert_eq!(
            colour().encode(&name("Green")),
            Ok(Encoded::Slot(Slot::from_i32(1)))
        );
        assert_eq!(
            level().encode(&name("high")),
            Ok(Encoded::Slot(Slot::from_i32(5)))
        );
    }

    #[test]
    fn encode_when_not_a_member_then_out_of_range() {
        assert_eq!(
            colour().encode(&name("PURPLE")),
            Err(EncodeError::OutOfRange)
        );
    }

    #[test]
    fn encode_when_value_is_not_a_name_then_type_mismatch() {
        assert_eq!(
            colour().encode(&Value::Int(1)),
            Err(EncodeError::TypeMismatch)
        );
        assert_eq!(
            colour().encode(&Value::String(String::from("RED"))),
            Err(EncodeError::TypeMismatch)
        );
    }
}
