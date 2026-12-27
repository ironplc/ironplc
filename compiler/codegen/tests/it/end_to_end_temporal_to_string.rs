//! End-to-end tests for the conversions of a time or a date to a `STRING`,
//! which write its literal
//! (`specs/design/library-interfaces/twincat-time-to-string.md`).

use ironplc_parser::options::{CompilerOptions, Profile};
use rstest::rstest;

use crate::common::{Snapshot, Value};

/// The `STRING` that `{function}(x)` gives for `x : {ty} := {value}` under
/// `options`.
fn converted(options: &CompilerOptions, function: &str, ty: &str, value: &str) -> Value {
    let source = format!(
        "
PROGRAM main
  VAR
    x : {ty} := {value};
    s : STRING;
  END_VAR
  s := {function}(x);
END_PROGRAM
"
    );
    Snapshot::run(&source, options).read("s")
}

/// REQ-LOW-codegen-236: under the `twincat` profile, a conversion writes the
/// text TwinCAT was observed to write for the same value, and the text the
/// spec chooses where it is not established.
#[rstest]
// Observed in TcUnit-Verifier.
#[case::time("TIME_TO_STRING", "TIME", "T#12H34M15S10MS", "T#12h34m15s10ms")]
#[case::ltime(
    "LTIME_TO_STRING",
    "LTIME",
    "LTIME#1000D15H23M12S34MS2US44NS",
    "LTIME#1000d15h23m12s34ms2us44ns"
)]
#[case::ltime_largest(
    "LTIME_TO_STRING",
    "LTIME",
    "LTIME#213503D23H34M33S709MS551US615NS",
    "LTIME#213503d23h34m33s709ms551us615ns"
)]
#[case::tod("TOD_TO_STRING", "TOD", "TIME_OF_DAY#06:21:11.492", "TOD#06:21:11.492")]
#[case::time_of_day(
    "TIME_OF_DAY_TO_STRING",
    "TIME_OF_DAY",
    "TIME_OF_DAY#15:36:30.123",
    "TOD#15:36:30.123"
)]
#[case::date("DATE_TO_STRING", "DATE", "DATE#1996-05-06", "D#1996-05-06")]
#[case::dt(
    "DT_TO_STRING",
    "DT",
    "DATE_AND_TIME#1972-03-29-00:00:00",
    "DT#1972-03-29-00:00:00"
)]
#[case::date_and_time(
    "DATE_AND_TIME_TO_STRING",
    "DATE_AND_TIME",
    "DATE_AND_TIME#1996-05-06-15:36:30",
    "DT#1996-05-06-15:36:30"
)]
// Documented by Beckhoff.
#[case::time_ms("TIME_TO_STRING", "TIME", "T#12ms", "T#12ms")]
#[case::dt_minutes("DT_TO_STRING", "DT", "DT#1998-02-13-14:20", "DT#1998-02-13-14:20:00")]
// Not established; the spec's choices.
#[case::time_largest("TIME_TO_STRING", "TIME", "T#49D17H2M47S295MS", "T#49d17h2m47s295ms")]
#[case::time_zero_units("TIME_TO_STRING", "TIME", "T#1h0m5s", "T#1h5s")]
#[case::time_zero("TIME_TO_STRING", "TIME", "T#0s", "T#0ms")]
#[case::ltime_zero("LTIME_TO_STRING", "LTIME", "LTIME#0s", "LTIME#0ns")]
#[case::tod_whole_second("TOD_TO_STRING", "TOD", "TOD#12:00:00", "TOD#12:00:00.000")]
#[case::date_largest("DATE_TO_STRING", "DATE", "D#2106-02-07", "D#2106-02-07")]
fn temporal_to_string_when_twincat_then_literal(
    #[case] function: &str,
    #[case] ty: &str,
    #[case] value: &str,
    #[case] expected: &str,
) {
    let options = CompilerOptions::from_profile(Profile::TwinCat);
    assert_eq!(converted(&options, function, ty, value), expected);
}

/// REQ-LOW-codegen-236: every profile writes the same text, and where a
/// duration is signed, a negative one has a `-` after its keyword.
#[rstest]
#[case::ed2_time(Profile::Iec61131_3Ed2, "TIME", "T#1h5s", "T#1h5s")]
#[case::ed2_negative_time(Profile::Iec61131_3Ed2, "TIME", "T#-1s500ms", "T#-1s500ms")]
#[case::ed3_negative_ltime(Profile::Iec61131_3Ed3, "LTIME", "LTIME#-1ms1ns", "LTIME#-1ms1ns")]
#[case::codesys_time(Profile::Codesys, "TIME", "T#2d", "T#2d")]
fn temporal_to_string_when_profile_then_same_literal(
    #[case] profile: Profile,
    #[case] ty: &str,
    #[case] value: &str,
    #[case] expected: &str,
) {
    let options = CompilerOptions::from_profile(profile);
    let function = format!("{ty}_TO_STRING");
    assert_eq!(converted(&options, &function, ty, value), expected);
}

/// REQ-LOW-codegen-233: a literal longer than its result's capacity is cut at
/// the capacity.
#[test]
fn temporal_to_string_when_result_shorter_than_literal_then_cut() {
    let source = "
PROGRAM main
  VAR
    x : DT := DT#1996-05-06-15:36:30;
    s : STRING[10];
  END_VAR
  s := DT_TO_STRING(x);
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &CompilerOptions::from_profile(Profile::TwinCat));
    assert_eq!(snapshot.read("s"), "DT#1996-05");
}
