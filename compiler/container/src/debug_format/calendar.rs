//! How the calendar types are stored, and their conversion to and from the
//! `time` crate's types.
//!
//! The units are fixed by codegen —
//! [ADR-0025](../../../../specs/adrs/0025-datetime-unsigned-representation.md)
//! and its amendment:
//!
//! | Type | Slot | Unit |
//! |------|------|------|
//! | `DATE`, `DATE_AND_TIME` | u32 | seconds since 1970-01-01 |
//! | `LDATE`, `LDATE_AND_TIME` | u64 | seconds since 1970-01-01 |
//! | `TIME_OF_DAY` | u32 | milliseconds since midnight |
//! | `LTIME_OF_DAY` | u64 | milliseconds since midnight |
//!
//! This module converts between those counts and the `time` crate's types;
//! [`ValueType`](super::ValueType) chooses the slot width.

use time::{Date, Duration, PrimitiveDateTime, Time};

/// Seconds in one day.
const SECONDS_PER_DAY: u64 = 86_400;
/// Milliseconds in one day.
const MILLISECONDS_PER_DAY: u64 = 86_400_000;
/// Nanoseconds in one millisecond.
const NANOSECONDS_PER_MILLISECOND: u32 = 1_000_000;
/// Julian day number of 1970-01-01, the day every calendar type counts from.
const UNIX_EPOCH_JULIAN_DAY: i32 = 2_440_588;

/// The day `seconds` after 1970-01-01, or `None` after the last day a
/// [`Date`] holds (9999-12-31).
///
/// A part of a day is dropped, so a date that holds one reads as its day, as
/// a calendar shows it (REQ-VA-vm-variables-026).
pub(super) fn date_from_seconds(seconds: u64) -> Option<Date> {
    let days = i32::try_from(seconds / SECONDS_PER_DAY).ok()?;
    Date::from_julian_day(UNIX_EPOCH_JULIAN_DAY.checked_add(days)?).ok()
}

/// The time of day `milliseconds` after midnight.
///
/// A count past midnight, which the program computes when it adds to a time
/// of day without wrapping, wraps within the day, as a clock shows it
/// (REQ-VA-vm-variables-026).
pub(super) fn time_of_day_from_milliseconds(milliseconds: u64) -> Time {
    // The remainder is less than a day, so the cast cannot wrap.
    let within_day = (milliseconds % MILLISECONDS_PER_DAY) as i64;
    Time::MIDNIGHT + Duration::milliseconds(within_day)
}

/// The date and time `seconds` after 1970-01-01-00:00:00, or `None` after the
/// last day a [`Date`] holds (9999-12-31).
pub(super) fn date_and_time_from_seconds(seconds: u64) -> Option<PrimitiveDateTime> {
    let date = date_from_seconds(seconds)?;
    // The remainder is less than a day, so the cast cannot wrap.
    let within_day = (seconds % SECONDS_PER_DAY) as i64;
    Some(PrimitiveDateTime::new(
        date,
        Time::MIDNIGHT + Duration::seconds(within_day),
    ))
}

/// The seconds from 1970-01-01 to `date`, or `None` for a day before then.
pub(super) fn seconds_from_date(date: Date) -> Option<u64> {
    let days = u64::try_from(date.to_julian_day() - UNIX_EPOCH_JULIAN_DAY).ok()?;
    days.checked_mul(SECONDS_PER_DAY)
}

/// The milliseconds from midnight to `time`, or `None` when it has a part
/// finer than a millisecond.
pub(super) fn milliseconds_from_time_of_day(time: Time) -> Option<u64> {
    if !time
        .nanosecond()
        .is_multiple_of(NANOSECONDS_PER_MILLISECOND)
    {
        return None;
    }
    let (hour, minute, second, millisecond) = time.as_hms_milli();
    Some(
        ((u64::from(hour) * 60 + u64::from(minute)) * 60 + u64::from(second)) * 1_000
            + u64::from(millisecond),
    )
}

/// The seconds from 1970-01-01-00:00:00 to `date_and_time`, or `None` before
/// then or when it has a part finer than a second.
pub(super) fn seconds_from_date_and_time(date_and_time: PrimitiveDateTime) -> Option<u64> {
    if date_and_time.nanosecond() != 0 {
        return None;
    }
    let (hour, minute, second) = date_and_time.as_hms();
    let within_day = (u64::from(hour) * 60 + u64::from(minute)) * 60 + u64::from(second);
    seconds_from_date(date_and_time.date())?.checked_add(within_day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::{date, datetime, time};

    #[test]
    fn date_from_seconds_when_whole_days_then_that_day() {
        assert_eq!(date_from_seconds(0), Some(date!(1970 - 01 - 01)));
        assert_eq!(
            date_from_seconds(1_705_276_800),
            Some(date!(2024 - 01 - 15))
        );
        assert_eq!(date_from_seconds(951_782_400), Some(date!(2000 - 02 - 29)));
    }

    #[test]
    fn date_from_seconds_when_part_of_a_day_then_that_day() {
        assert_eq!(
            date_from_seconds(SECONDS_PER_DAY - 1),
            Some(date!(1970 - 01 - 01))
        );
    }

    #[test]
    fn date_from_seconds_when_after_last_day_of_date_then_none() {
        let last_day = seconds_from_date(Date::MAX).unwrap();
        assert_eq!(date_from_seconds(last_day), Some(Date::MAX));
        assert_eq!(date_from_seconds(last_day + SECONDS_PER_DAY), None);
        assert_eq!(date_from_seconds(u64::MAX), None);
    }

    #[test]
    fn time_of_day_from_milliseconds_when_within_day_then_clock_time() {
        assert_eq!(time_of_day_from_milliseconds(0), Time::MIDNIGHT);
        assert_eq!(
            time_of_day_from_milliseconds(86_399_999),
            time!(23:59:59.999)
        );
    }

    #[test]
    fn time_of_day_from_milliseconds_when_past_midnight_then_wraps() {
        assert_eq!(
            time_of_day_from_milliseconds(MILLISECONDS_PER_DAY + 1_000),
            time!(0:00:01)
        );
        assert_eq!(time_of_day_from_milliseconds(u64::MAX), time!(14:25:51.615));
    }

    #[test]
    fn date_and_time_from_seconds_when_in_range_then_date_and_clock_time() {
        assert_eq!(
            date_and_time_from_seconds(1_705_329_000),
            Some(datetime!(2024-01-15 14:30:00))
        );
    }

    #[test]
    fn date_and_time_from_seconds_when_after_last_day_of_date_then_none() {
        let last_day = seconds_from_date(Date::MAX).unwrap();
        assert_eq!(
            date_and_time_from_seconds(last_day + SECONDS_PER_DAY - 1),
            Some(datetime!(9999-12-31 23:59:59))
        );
        assert_eq!(date_and_time_from_seconds(last_day + SECONDS_PER_DAY), None);
    }

    #[test]
    fn seconds_from_date_when_from_1970_then_seconds_since_epoch() {
        assert_eq!(seconds_from_date(date!(1970 - 01 - 01)), Some(0));
        assert_eq!(
            seconds_from_date(date!(2024 - 01 - 15)),
            Some(1_705_276_800)
        );
    }

    #[test]
    fn seconds_from_date_when_before_1970_then_none() {
        assert_eq!(seconds_from_date(date!(1969 - 12 - 31)), None);
    }

    #[test]
    fn milliseconds_from_time_of_day_when_whole_milliseconds_then_count() {
        assert_eq!(milliseconds_from_time_of_day(Time::MIDNIGHT), Some(0));
        assert_eq!(
            milliseconds_from_time_of_day(time!(23:59:59.999)),
            Some(86_399_999)
        );
    }

    #[test]
    fn milliseconds_from_time_of_day_when_finer_than_millisecond_then_none() {
        assert_eq!(
            milliseconds_from_time_of_day(time!(0:00:00.000_000_1)),
            None
        );
    }

    #[test]
    fn seconds_from_date_and_time_when_whole_seconds_then_count() {
        assert_eq!(
            seconds_from_date_and_time(datetime!(2024-01-15 14:30:00)),
            Some(1_705_329_000)
        );
    }

    #[test]
    fn seconds_from_date_and_time_when_finer_than_second_or_before_1970_then_none() {
        assert_eq!(
            seconds_from_date_and_time(datetime!(2024-01-15 14:30:00.5)),
            None
        );
        assert_eq!(
            seconds_from_date_and_time(datetime!(1969-12-31 23:59:59)),
            None
        );
    }
}
