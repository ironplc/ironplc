//! The number a sparkline draws a value at.

use ironplc_container::debug_format::Value;
use time::{Date, Time};

use crate::variable::Variable;

/// Nanoseconds, the unit of [`Value::Duration`], in a millisecond.
const NANOS_PER_MILLISECOND: f64 = 1e6;

/// The number of `value`, which `variable` holds, or `None` for a value that
/// has none (`specs/design/variable-history.md` §2.1).
///
/// A string has none of its own, because its number depends on the contents
/// recorded before it.
pub(super) fn number(variable: &Variable, value: &Value) -> Option<f64> {
    match value {
        Value::Bool(value) => Some(f64::from(u8::from(*value))),
        Value::Int(value) => Some(*value as f64),
        Value::Bits(value) => Some(*value as f64),
        Value::Real(value) => value.is_finite().then_some(*value),
        Value::Duration(nanoseconds) => Some(*nanoseconds as f64 / NANOS_PER_MILLISECOND),
        Value::Date(date) => Some(seconds_since_epoch(*date, Time::MIDNIGHT)),
        Value::TimeOfDay(time) => Some((*time - Time::MIDNIGHT).whole_milliseconds() as f64),
        Value::DateAndTime(value) => Some(seconds_since_epoch(value.date(), value.time())),
        Value::Enumerated(name) => variable
            .enumeration_members()?
            .find(|(member, _)| member == name)
            .map(|(_, number)| f64::from(number)),
        _ => None,
    }
}

/// The whole seconds from 1970-01-01-00:00:00 to `time` on `date`.
fn seconds_since_epoch(date: Date, time: Time) -> f64 {
    date.with_time(time).assume_utc().unix_timestamp() as f64
}
