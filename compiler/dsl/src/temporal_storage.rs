//! What a temporal type stores: the unit its value counts, and how many bits
//! of which signedness hold the count.
//!
//! A time or date value is an integer count. A `TIME` or a time of day
//! counts milliseconds (ADR-0021, ADR-0025), an `LTIME` nanoseconds
//! (ADR-0087), and a date or a date and time seconds since 1970-01-01
//! (ADR-0025). Whether an `LTIME` is signed is a behavior policy
//! ([`TemporalPolicies`]). [`TemporalStorage::of`] is the one
//! place that says so: a literal gives its value exactly, in nanoseconds, and
//! every stage that needs the count a type stores, whether to check a range,
//! to initialize a variable or to convert between units, asks the storage of
//! that type for it.

use crate::common::ConstantKind;
use crate::time::{StoredCount, TemporalWidth};

/// The four families of temporal types, each a pair of a 32-bit and a 64-bit
/// member: `TIME`/`LTIME`, `TIME_OF_DAY`/`LTIME_OF_DAY`, `DATE`/`LDATE` and
/// `DATE_AND_TIME`/`LDATE_AND_TIME`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalFamily {
    Duration,
    TimeOfDay,
    Date,
    DateAndTime,
}

/// The behavior policies that decide the storage of a temporal type
/// (ADR-0049 rule 7): the compiler options select them, and every stage that
/// asks [`TemporalStorage::of`] passes them on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TemporalPolicies {
    /// Whether a `TIME` is an unsigned count, rather than a signed one
    /// (ADR-0088).
    pub time_unsigned: bool,
    /// Whether an `LTIME` is an unsigned count, rather than a signed one
    /// (ADR-0087).
    pub ltime_unsigned: bool,
}

/// The unit a temporal type counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalUnit {
    Nanoseconds,
    Milliseconds,
    Seconds,
}

impl TemporalUnit {
    /// The nanoseconds in one unit.
    pub const fn nanoseconds(self) -> i128 {
        match self {
            TemporalUnit::Nanoseconds => 1,
            TemporalUnit::Milliseconds => 1_000_000,
            TemporalUnit::Seconds => 1_000_000_000,
        }
    }
}

/// The count a temporal type stores: its unit, and the bits that hold it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemporalStorage {
    /// The family whose storage this is.
    pub family: TemporalFamily,
    /// The unit the count is in.
    pub unit: TemporalUnit,
    /// How many bits hold the count: 32 for the short member, 64 for the
    /// long one.
    pub bits: u32,
    /// Whether those bits are signed. A `TIME` (ADR-0088) and an `LTIME`
    /// (ADR-0087) are as the policies select; the calendar types are
    /// unsigned counts from the epoch or from midnight (ADR-0025).
    pub signed: bool,
}

impl TemporalStorage {
    /// The storage of the `width` member of `family`, under `policies`.
    pub fn of(family: TemporalFamily, width: TemporalWidth, policies: TemporalPolicies) -> Self {
        let (unit, signed) = match (family, width) {
            (TemporalFamily::Duration, TemporalWidth::Short) => {
                (TemporalUnit::Milliseconds, !policies.time_unsigned)
            }
            (TemporalFamily::Duration, TemporalWidth::Long) => {
                (TemporalUnit::Nanoseconds, !policies.ltime_unsigned)
            }
            (TemporalFamily::TimeOfDay, _) => (TemporalUnit::Milliseconds, false),
            (TemporalFamily::Date | TemporalFamily::DateAndTime, _) => {
                (TemporalUnit::Seconds, false)
            }
        };
        Self {
            family,
            unit,
            bits: width.bits(),
            signed,
        }
    }

    /// Whether this storage holds a value of `nanoseconds` exactly: whether
    /// the value is a whole number of the unit. Whether the count fits the
    /// bits is a separate question.
    pub fn is_exact(&self, nanoseconds: i128) -> bool {
        nanoseconds % self.unit.nanoseconds() == 0
    }

    /// The count this storage gives a value of `nanoseconds`, with the bits
    /// that hold it.
    ///
    /// The part of the value finer than the unit is dropped: a duration
    /// rounds toward zero, so `T#-1.5ms` is -1 ms, and a calendar value,
    /// which counts from an epoch, rounds down to the instant it is in, so
    /// half a second before 1970-01-01 is -1 s. The count is computed wider
    /// than any storage, so a value the bits cannot hold arrives intact for
    /// the caller to judge.
    pub fn count(&self, nanoseconds: i128) -> StoredCount {
        let unit = self.unit.nanoseconds();
        let count = match self.family {
            TemporalFamily::Duration => nanoseconds / unit,
            TemporalFamily::TimeOfDay | TemporalFamily::Date | TemporalFamily::DateAndTime => {
                nanoseconds.div_euclid(unit)
            }
        };
        StoredCount {
            count,
            bits: self.bits,
            signed: self.signed,
        }
    }
}

impl ConstantKind {
    /// The family of a temporal literal, and its value exactly in
    /// nanoseconds; `None` for any other constant.
    pub fn temporal_value(&self) -> Option<(TemporalFamily, i128)> {
        match self {
            ConstantKind::Duration(literal) => {
                Some((TemporalFamily::Duration, literal.nanoseconds()))
            }
            ConstantKind::TimeOfDay(literal) => {
                Some((TemporalFamily::TimeOfDay, literal.nanoseconds()))
            }
            ConstantKind::Date(literal) => Some((TemporalFamily::Date, literal.nanoseconds())),
            ConstantKind::DateAndTime(literal) => {
                Some((TemporalFamily::DateAndTime, literal.nanoseconds()))
            }
            _ => None,
        }
    }

    /// The count a temporal literal holds and the storage its own type gives
    /// it under `policies`; `None` for any other constant.
    pub fn temporal_stored_count(&self, policies: TemporalPolicies) -> Option<StoredCount> {
        match self {
            ConstantKind::Duration(literal) => Some(literal.stored_count(policies)),
            ConstantKind::TimeOfDay(literal) => Some(literal.stored_count(policies)),
            ConstantKind::Date(literal) => Some(literal.stored_count(policies)),
            ConstantKind::DateAndTime(literal) => Some(literal.stored_count(policies)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_when_time_then_signed_milliseconds() {
        assert_eq!(
            TemporalStorage {
                family: TemporalFamily::Duration,
                unit: TemporalUnit::Milliseconds,
                bits: 32,
                signed: true,
            },
            TemporalStorage::of(
                TemporalFamily::Duration,
                TemporalWidth::Short,
                TemporalPolicies::default()
            )
        );
    }

    #[test]
    fn of_when_ltime_then_nanoseconds_signed_as_policy_selects() {
        let signed = TemporalStorage::of(
            TemporalFamily::Duration,
            TemporalWidth::Long,
            TemporalPolicies::default(),
        );
        assert_eq!(TemporalUnit::Nanoseconds, signed.unit);
        assert_eq!(64, signed.bits);
        assert!(signed.signed);

        let unsigned = TemporalStorage::of(
            TemporalFamily::Duration,
            TemporalWidth::Long,
            TemporalPolicies {
                ltime_unsigned: true,
                ..TemporalPolicies::default()
            },
        );
        assert_eq!(TemporalUnit::Nanoseconds, unsigned.unit);
        assert!(!unsigned.signed);
    }

    #[test]
    fn of_when_date_and_time_then_unsigned_seconds() {
        let storage = TemporalStorage::of(
            TemporalFamily::DateAndTime,
            TemporalWidth::Short,
            TemporalPolicies::default(),
        );
        assert_eq!(TemporalUnit::Seconds, storage.unit);
        assert_eq!(32, storage.bits);
        assert!(!storage.signed);
    }

    #[test]
    fn is_exact_when_whole_units_then_true() {
        let storage = TemporalStorage::of(
            TemporalFamily::Duration,
            TemporalWidth::Short,
            TemporalPolicies::default(),
        );
        assert!(storage.is_exact(-3_000_000));
        assert!(!storage.is_exact(1_500_000));
    }

    #[test]
    fn count_when_calendar_value_before_epoch_has_fraction_then_rounded_down() {
        let storage = TemporalStorage::of(
            TemporalFamily::DateAndTime,
            TemporalWidth::Short,
            TemporalPolicies::default(),
        );
        assert_eq!(-1, storage.count(-500_000_000).count);
    }

    #[test]
    fn count_when_fraction_of_unit_then_rounded_toward_zero() {
        let storage = TemporalStorage::of(
            TemporalFamily::Duration,
            TemporalWidth::Short,
            TemporalPolicies::default(),
        );
        assert_eq!(1, storage.count(1_500_000).count);
        assert_eq!(-1, storage.count(-1_500_000).count);
    }
}
