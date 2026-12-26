//! Time-of-day and date-and-time literals that leave out the seconds.

use super::common::*;

/// A literal without seconds renders with `:00` seconds, the spelling every
/// dialect parses, to the same value.
#[rstest::rstest]
#[case::tod("t : TOD := TOD#12:30;", "TIME_OF_DAY#12:30:00")]
#[case::ltod("t : LTOD := LTOD#12:30;", "LTIME_OF_DAY#12:30:00")]
#[case::dt("d : DT := DT#2000-01-01-00:00;", "DATE_AND_TIME#2000-01-01-00:00:00")]
#[case::ldt(
    "d : LDT := LDT#2000-01-01-13:54;",
    "LDATE_AND_TIME#2000-01-01-13:54:00"
)]
fn write_to_string_when_daytime_without_seconds_then_renders_zero_seconds(
    #[case] declaration: &str,
    #[case] expected: &str,
) {
    let source = format!("PROGRAM main\nVAR\n  {declaration}\nEND_VAR\nEND_PROGRAM");
    let options = CompilerOptions {
        allow_time_of_day_without_seconds: true,
        ..edition3()
    };
    let rendered = assert_round_trips(&source, &options);
    assert!(rendered.contains(expected), "{rendered}");
    parse_program(&rendered, &FileId::default(), &edition3())
        .unwrap_or_else(|e| panic!("rendering needs the flag: {e:?}\n{rendered}"));
}
