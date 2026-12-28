//! The number a chart draws a value at
//! (`specs/design/variable-history.md` §2.1).

use ironplc_container::debug_format::Value;
use ironplc_container::Slot;
use time::{Date, Time};

use crate::string_contents::ContentNumber;
use crate::variable::Variable;

/// Nanoseconds, the unit of [`Value::Duration`], in a millisecond.
const NANOS_PER_MILLISECOND: f64 = 1e6;

/// The number a chart draws a value at. It is always finite.
///
/// What it counts depends on the type of the variable: a `TIME` is in
/// milliseconds, a `DATE` in seconds since 1970-01-01, and a string has the
/// number that stands for its content. An integer beyond
/// 2^53 is rounded to the nearest number an `f64` holds.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct ChartNumber(f64);

impl ChartNumber {
    /// The number itself.
    pub const fn get(self) -> f64 {
        self.0
    }

    /// The number that stands for a string's content.
    pub(crate) fn of_content(number: ContentNumber) -> Self {
        ChartNumber(number.raw() as f64)
    }

    /// The number of the value `slot` holds for `variable`, or `None` for a
    /// value that has none, such as an infinite `REAL`.
    pub(crate) fn of_slot(variable: &Variable, slot: Slot) -> Option<Self> {
        let number = match variable.decode_slot(slot).ok()? {
            Value::Bool(value) => f64::from(u8::from(value)),
            Value::Int(value) => value as f64,
            Value::Bits(value) => value as f64,
            Value::Real(value) => value,
            Value::Duration(nanoseconds) => nanoseconds as f64 / NANOS_PER_MILLISECOND,
            Value::Date(date) => seconds_since_1970(date, Time::MIDNIGHT),
            Value::TimeOfDay(time) => (time - Time::MIDNIGHT).whole_milliseconds() as f64,
            Value::DateAndTime(value) => seconds_since_1970(value.date(), value.time()),
            Value::Enumerated(name) => variable
                .enumeration_members()?
                .find(|(member, _)| *member == name)
                .map(|(_, number)| f64::from(number))?,
            _ => return None,
        };
        number.is_finite().then_some(ChartNumber(number))
    }
}

/// The whole seconds from 1970-01-01-00:00:00 to `time` on `date`.
fn seconds_since_1970(date: Date, time: Time) -> f64 {
    date.with_time(time).assume_utc().unix_timestamp() as f64
}
