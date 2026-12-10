//! Rendering of the IEC 61131-3 duration and calendar types.
//!
//! A duration or calendar value reaches this module decoded by
//! [`ValueType::decode_slot`](super::ValueType::decode_slot), which owns how
//! each is stored (see `calendar`), so this module owns only the literal
//! syntax each displays as.
//!
//! Durations render in milliseconds rather than in the largest unit that fits
//! (`T#1500ms`, not `T#1.5s`): the value is then exact, unit-stable across the
//! whole range, and reparses as the same literal. Note that IEC puts the sign
//! after the `#` — `T#-250ms`, never `-T#250ms`.

use std::format;
use std::string::String;

use time::{Date, PrimitiveDateTime, Time};

/// Renders a duration held as milliseconds: `T#-250ms`, `LTIME#10000ms`.
pub(super) fn format_duration(prefix: &str, ms: i64) -> String {
    format!("{prefix}#{ms}ms")
}

/// Renders a date: `D#2024-01-15`.
pub(super) fn format_date(prefix: &str, date: Date) -> String {
    format!("{prefix}#{}", calendar_date(date))
}

/// Renders a time of day: `TOD#14:30:00`, or `TOD#23:59:59.999` when there is
/// a millisecond part.
pub(super) fn format_time_of_day(prefix: &str, time: Time) -> String {
    format!("{prefix}#{}", clock_time(time))
}

/// Renders a date and time: `DT#2024-01-15-14:30:00`.
pub(super) fn format_date_and_time(prefix: &str, stamp: PrimitiveDateTime) -> String {
    format!(
        "{prefix}#{}-{}",
        calendar_date(stamp.date()),
        clock_time(stamp.time())
    )
}

/// `YYYY-MM-DD`.
fn calendar_date(date: Date) -> String {
    format!(
        "{}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// `HH:MM:SS`, then `.mmm` when there is a millisecond part.
fn clock_time(time: Time) -> String {
    let (hour, minute, second, millisecond) = time.as_hms_milli();
    if millisecond == 0 {
        format!("{hour:02}:{minute:02}:{second:02}")
    } else {
        format!("{hour:02}:{minute:02}:{second:02}.{millisecond:03}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;
    use time::macros::{date, datetime, time};

    #[rstest]
    #[case(0, "T#0ms")]
    #[case(250, "T#250ms")]
    #[case(1500, "T#1500ms")]
    #[case(-250, "T#-250ms")]
    fn format_duration_when_milliseconds_then_sign_follows_the_hash(
        #[case] ms: i64,
        #[case] expected: &str,
    ) {
        assert_eq!(format_duration("T", ms), expected);
    }

    #[test]
    fn format_duration_when_ltime_then_uses_its_own_prefix() {
        assert_eq!(format_duration("LTIME", 10_000), "LTIME#10000ms");
    }

    #[rstest]
    #[case(date!(1970 - 01 - 01), "D#1970-01-01")]
    #[case(date!(2024 - 01 - 15), "D#2024-01-15")]
    #[case(date!(2000 - 02 - 29), "D#2000-02-29")]
    #[case(date!(2100 - 01 - 01), "D#2100-01-01")]
    fn format_date_when_date_then_iso_calendar_date(#[case] date: Date, #[case] expected: &str) {
        assert_eq!(format_date("D", date), expected);
    }

    #[test]
    fn format_date_when_ldate_then_uses_its_own_prefix() {
        assert_eq!(
            format_date("LDATE", date!(2024 - 01 - 15)),
            "LDATE#2024-01-15"
        );
    }

    #[rstest]
    #[case(Time::MIDNIGHT, "TOD#00:00:00")]
    #[case(time!(14:30), "TOD#14:30:00")]
    #[case(time!(23:59:59.999), "TOD#23:59:59.999")]
    fn format_time_of_day_when_time_then_clock_time(#[case] time: Time, #[case] expected: &str) {
        assert_eq!(format_time_of_day("TOD", time), expected);
    }

    #[test]
    fn format_time_of_day_when_ltod_then_uses_its_own_prefix() {
        assert_eq!(format_time_of_day("LTOD", time!(14:30)), "LTOD#14:30:00");
    }

    #[rstest]
    #[case(datetime!(1970-01-01 0:00), "DT#1970-01-01-00:00:00")]
    #[case(datetime!(2024-01-15 14:30), "DT#2024-01-15-14:30:00")]
    fn format_date_and_time_when_date_and_time_then_date_and_clock_time(
        #[case] stamp: PrimitiveDateTime,
        #[case] expected: &str,
    ) {
        assert_eq!(format_date_and_time("DT", stamp), expected);
    }

    #[test]
    fn format_date_and_time_when_ldt_then_uses_its_own_prefix() {
        assert_eq!(
            format_date_and_time("LDT", datetime!(2024-01-15 14:30)),
            "LDT#2024-01-15-14:30:00"
        );
    }
}
