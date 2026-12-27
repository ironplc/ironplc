//! The text of a time or a date: the literal of its kind, which a conversion
//! to a `STRING` writes (`CONV_TIME_TO_STR` and its kin).
//!
//! The text is the one the clean-room spec
//! `specs/design/library-interfaces/twincat-time-to-string.md` establishes,
//! which IEC 61131-3 allows: `T#12h34m15s10ms`, `LTIME#1d2us`,
//! `TOD#06:21:11.492`, `D#1996-05-06` and `DT#1996-05-06-15:36:30`. Where
//! the spec leaves a case open, the choice is IronPLC's and is marked so
//! below. Each value is a `Display`, so `num_to_str` formats it straight into
//! a temp buffer slot, with no intermediate buffer.

use core::fmt::{self, Display, Formatter};

use ironplc_container::opcode::builtin;
use ironplc_container::Slot;

const NANOS_PER_MICRO: u64 = 1_000;
const NANOS_PER_MILLI: u64 = 1_000_000;
const MILLIS_PER_SECOND: u64 = 1_000;
const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 3_600;
const SECONDS_PER_DAY: u64 = 86_400;

/// The text of a time or a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TemporalText {
    /// A `TIME` or an `LTIME`.
    Duration(Duration),
    /// A `TOD`: milliseconds since midnight.
    TimeOfDay(u32),
    /// A `DATE`: seconds since 1970-01-01.
    Date(u32),
    /// A `DT`: seconds since 1970-01-01.
    DateAndTime(u32),
}

/// A duration: its sign and size, and whether it is an `LTIME`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Duration {
    negative: bool,
    nanos: u64,
    long: bool,
}

/// The text of `value`, the operand of the conversion `func_id`, or `None`
/// when `func_id` is not a conversion of a time or a date to a `STRING`.
pub(crate) fn temporal_text(func_id: u16, value: Slot) -> Option<TemporalText> {
    let text = match func_id {
        builtin::CONV_TIME_TO_STR => {
            let millis = value.as_i32();
            TemporalText::Duration(Duration {
                negative: millis < 0,
                nanos: u64::from(millis.unsigned_abs()) * NANOS_PER_MILLI,
                long: false,
            })
        }
        builtin::CONV_UTIME_TO_STR => TemporalText::Duration(Duration {
            negative: false,
            nanos: u64::from(value.as_i32() as u32) * NANOS_PER_MILLI,
            long: false,
        }),
        builtin::CONV_LTIME_TO_STR => {
            let nanos = value.as_i64();
            TemporalText::Duration(Duration {
                negative: nanos < 0,
                nanos: nanos.unsigned_abs(),
                long: true,
            })
        }
        builtin::CONV_ULTIME_TO_STR => TemporalText::Duration(Duration {
            negative: false,
            nanos: value.as_i64() as u64,
            long: true,
        }),
        builtin::CONV_TOD_TO_STR => TemporalText::TimeOfDay(value.as_i32() as u32),
        builtin::CONV_DATE_TO_STR => TemporalText::Date(value.as_i32() as u32),
        builtin::CONV_DT_TO_STR => TemporalText::DateAndTime(value.as_i32() as u32),
        _ => return None,
    };
    Some(text)
}

impl Display for TemporalText {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            TemporalText::Duration(duration) => duration.fmt(f),
            TemporalText::TimeOfDay(millis) => {
                let millis = u64::from(millis);
                let seconds = millis / MILLIS_PER_SECOND;
                // Three digits of milliseconds always, `.000` included: the
                // spec does not establish whether TwinCAT writes `.000`.
                write!(f, "TOD#")?;
                write_clock(f, seconds)?;
                write!(f, ".{:03}", millis % MILLIS_PER_SECOND)
            }
            TemporalText::Date(seconds) => {
                write!(f, "D#")?;
                write_date(f, u64::from(seconds) / SECONDS_PER_DAY)
            }
            TemporalText::DateAndTime(seconds) => {
                let seconds = u64::from(seconds);
                write!(f, "DT#")?;
                write_date(f, seconds / SECONDS_PER_DAY)?;
                write!(f, "-")?;
                write_clock(f, seconds % SECONDS_PER_DAY)
            }
        }
    }
}

impl Display for Duration {
    /// The keyword, a `-` when negative (IEC 61131-3 table 7), then each unit
    /// that is not zero, largest first, its number unpadded. A zero duration
    /// writes its smallest unit, `T#0ms` and `LTIME#0ns`. Writing days in a
    /// `TIME`, leaving out the zero units and the text of zero are IronPLC's
    /// choices: the spec does not establish them.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let keyword = if self.long { "LTIME#" } else { "T#" };
        write!(f, "{keyword}")?;
        if self.negative {
            write!(f, "-")?;
        }
        let units: &[(u64, &str)] = &[
            (SECONDS_PER_DAY * MILLIS_PER_SECOND * NANOS_PER_MILLI, "d"),
            (SECONDS_PER_HOUR * MILLIS_PER_SECOND * NANOS_PER_MILLI, "h"),
            (
                SECONDS_PER_MINUTE * MILLIS_PER_SECOND * NANOS_PER_MILLI,
                "m",
            ),
            (MILLIS_PER_SECOND * NANOS_PER_MILLI, "s"),
            (NANOS_PER_MILLI, "ms"),
            (NANOS_PER_MICRO, "us"),
            (1, "ns"),
        ];
        // A `TIME` counts milliseconds, so it has no smaller unit to write.
        let units = if self.long { units } else { &units[..5] };
        if self.nanos == 0 {
            let smallest = if self.long { "ns" } else { "ms" };
            return write!(f, "0{smallest}");
        }
        let mut rest = self.nanos;
        for (size, name) in units {
            let count = rest / size;
            rest %= size;
            if count != 0 {
                write!(f, "{count}{name}")?;
            }
        }
        Ok(())
    }
}

/// Writes `seconds` since midnight as `hh:mm:ss`.
fn write_clock(f: &mut Formatter<'_>, seconds: u64) -> fmt::Result {
    write!(
        f,
        "{:02}:{:02}:{:02}",
        seconds / SECONDS_PER_HOUR,
        seconds % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
        seconds % SECONDS_PER_MINUTE
    )
}

/// Writes the day `days` after 1970-01-01 as `yyyy-MM-dd`, in the proleptic
/// Gregorian calendar.
fn write_date(f: &mut Formatter<'_>, days: u64) -> fmt::Result {
    let (year, month, day) = civil_from_days(days);
    write!(f, "{year:04}-{month:02}-{day:02}")
}

/// The year, month and day of the day `days` after 1970-01-01.
///
/// Counts in 400-year eras of 146097 days, starting each year on 1 March so
/// that the leap day ends it.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    // Days from 0000-03-01 to 1970-01-01.
    let z = days + 719_468;
    let era = z / 146_097;
    let day_of_era = z % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // The month counted from March, 0 to 11.
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    /// The text of `value` converted by `func_id`.
    fn text(func_id: u16, value: Slot) -> String {
        temporal_text(func_id, value).unwrap().to_string()
    }

    /// Seconds since 1970-01-01 of the start of the day `days` after it.
    fn date_seconds(days: u32) -> u32 {
        days * SECONDS_PER_DAY as u32
    }

    #[rstest]
    // The values TcUnit-Verifier observed TwinCAT to write.
    #[case::observed_hours(45_255_010, "T#12h34m15s10ms")]
    #[case::observed_minutes_seconds(41_653_244, "T#11h34m13s244ms")]
    #[case::beckhoff_example(12, "T#12ms")]
    #[case::zero(0, "T#0ms")]
    #[case::zero_units_left_out(3_605_000, "T#1h5s")]
    #[case::days(90_061_001, "T#1d1h1m1s1ms")]
    #[case::negative(-1_500, "T#-1s500ms")]
    #[case::most_negative(i32::MIN, "T#-24d20h31m23s648ms")]
    fn temporal_text_when_signed_time_then_literal(#[case] millis: i32, #[case] expected: &str) {
        assert_eq!(
            text(builtin::CONV_TIME_TO_STR, Slot::from_i32(millis)),
            expected
        );
    }

    #[rstest]
    #[case::largest(u32::MAX, "T#49d17h2m47s295ms")]
    #[case::zero(0, "T#0ms")]
    fn temporal_text_when_unsigned_time_then_literal(#[case] millis: u32, #[case] expected: &str) {
        assert_eq!(
            text(builtin::CONV_UTIME_TO_STR, Slot::from_i32(millis as i32)),
            expected
        );
    }

    #[rstest]
    #[case::observed_largest(u64::MAX, "LTIME#213503d23h34m33s709ms551us615ns")]
    #[case::observed(
        86_400_000_000_000_000 + 55_392_034_002_044,
        "LTIME#1000d15h23m12s34ms2us44ns"
    )]
    #[case::zero(0, "LTIME#0ns")]
    #[case::zero_units_left_out(86_400_000_002_000, "LTIME#1d2us")]
    fn temporal_text_when_unsigned_ltime_then_literal(#[case] nanos: u64, #[case] expected: &str) {
        assert_eq!(
            text(builtin::CONV_ULTIME_TO_STR, Slot::from_i64(nanos as i64)),
            expected
        );
    }

    #[rstest]
    #[case::negative(-1_000_001, "LTIME#-1ms1ns")]
    #[case::most_negative(i64::MIN, "LTIME#-106751d23h47m16s854ms775us808ns")]
    #[case::zero(0, "LTIME#0ns")]
    fn temporal_text_when_signed_ltime_then_literal(#[case] nanos: i64, #[case] expected: &str) {
        assert_eq!(
            text(builtin::CONV_LTIME_TO_STR, Slot::from_i64(nanos)),
            expected
        );
    }

    #[rstest]
    #[case::observed(56_190_123, "TOD#15:36:30.123")]
    #[case::observed_padded(22_871_492, "TOD#06:21:11.492")]
    #[case::midnight(0, "TOD#00:00:00.000")]
    #[case::last(86_399_999, "TOD#23:59:59.999")]
    fn temporal_text_when_time_of_day_then_literal(#[case] millis: u32, #[case] expected: &str) {
        assert_eq!(
            text(builtin::CONV_TOD_TO_STR, Slot::from_i32(millis as i32)),
            expected
        );
    }

    #[rstest]
    #[case::epoch(0, "D#1970-01-01")]
    #[case::observed(date_seconds(9_622), "D#1996-05-06")]
    #[case::observed_january(date_seconds(17_916), "D#2019-01-20")]
    #[case::leap_day(date_seconds(11_016), "D#2000-02-29")]
    #[case::time_of_day_dropped(date_seconds(1) + 3_600, "D#1970-01-02")]
    #[case::largest(u32::MAX, "D#2106-02-07")]
    fn temporal_text_when_date_then_literal(#[case] seconds: u32, #[case] expected: &str) {
        assert_eq!(
            text(builtin::CONV_DATE_TO_STR, Slot::from_i32(seconds as i32)),
            expected
        );
    }

    #[rstest]
    #[case::epoch(0, "DT#1970-01-01-00:00:00")]
    #[case::observed(831_396_990, "DT#1996-05-06-15:36:30")]
    #[case::observed_midnight(70_675_200, "DT#1972-03-29-00:00:00")]
    #[case::beckhoff_example(887_379_600, "DT#1998-02-13-14:20:00")]
    #[case::largest(u32::MAX, "DT#2106-02-07-06:28:15")]
    fn temporal_text_when_date_and_time_then_literal(#[case] seconds: u32, #[case] expected: &str) {
        assert_eq!(
            text(builtin::CONV_DT_TO_STR, Slot::from_i32(seconds as i32)),
            expected
        );
    }

    #[test]
    fn temporal_text_when_not_temporal_conversion_then_none() {
        assert_eq!(
            temporal_text(builtin::CONV_I32_TO_STR, Slot::from_i32(0)),
            None
        );
    }
}
