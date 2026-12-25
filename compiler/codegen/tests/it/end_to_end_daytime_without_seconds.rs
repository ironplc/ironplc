//! End-to-end tests for time-of-day and date-and-time literals that leave
//! out the seconds (`--allow-time-of-day-without-seconds`): the value is the
//! one the literal with `:00` seconds has.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::{datetime, time, Snapshot, Value};

#[rstest]
#[case::tod("t : TOD;", "t := TOD#12:30;", time!(12:30).into())]
#[case::time_of_day("t : TIME_OF_DAY;", "t := TIME_OF_DAY#23:59;", time!(23:59).into())]
#[case::ltod("t : LTOD;", "t := LTOD#06:21;", time!(06:21).into())]
#[case::dt(
    "t : DT;",
    "t := DT#2000-01-01-00:00;",
    datetime!(2000-01-01 00:00).into()
)]
#[case::date_and_time(
    "t : DATE_AND_TIME;",
    "t := DATE_AND_TIME#2019-01-20-13:54;",
    datetime!(2019-01-20 13:54).into()
)]
#[case::ldt(
    "t : LDT;",
    "t := LDT#2106-02-06-06:28;",
    datetime!(2106-02-06 06:28).into()
)]
fn end_to_end_when_daytime_literal_without_seconds_then_seconds_are_zero(
    #[case] declaration: &str,
    #[case] assignment: &str,
    #[case] expected: Value,
) {
    let source = format!(
        "
PROGRAM main
  VAR
    {declaration}
  END_VAR
  {assignment}
END_PROGRAM
"
    );
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    assert_eq!(Snapshot::run(&source, &options).read("t"), expected);
}
