//! End-to-end tests for duration literals written with the `us` and `ns`
//! units (REQ-TL-014).
//!
//! An `LTIME` counts nanoseconds (ADR-0087), so its `us` and `ns` parts are
//! stored exactly. A `TIME` counts milliseconds, so it takes a `us`/`ns` part
//! only where the parts come to whole milliseconds (`T#999us1000ns`); any
//! other is P2052, which the analyzer's tests cover.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::{assert_run_with, Duration};

/// 2^64 - 1 nanoseconds, the largest TwinCAT `LTIME`.
const LARGEST_TWINCAT_LTIME_NS: i128 = 18_446_744_073_709_551_615;

#[rstest]
#[case::time_whole_milliseconds("t : TIME;", "t := T#999us1000ns;", Duration::milliseconds(1))]
#[case::ltime_compound(
    "t : LTIME;",
    "t := LTIME#1000D15H23M12S34MS2US44NS;",
    Duration::nanoseconds_i128(86_455_392_034_002_044)
)]
#[case::ltime_negative("t : LTIME;", "t := LTIME#-1ms500us;", Duration::nanoseconds(-1_500_000))]
#[case::ltime_fixed_point_us("t : LTIME;", "t := LTIME#100.1us;", Duration::nanoseconds(100_100))]
fn end_to_end_when_sub_millisecond_units_then_value_exact(
    #[case] declaration: &str,
    #[case] assignment: &str,
    #[case] expected: Duration,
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

    assert_run_with(
        &source,
        &CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        &[("t", expected)],
    );
}

/// TcUnit's largest `LTIME`, 2^64 - 1 ns, is exact under the `twincat`
/// profile, which stores an `LTIME` unsigned.
#[test]
fn end_to_end_when_largest_twincat_ltime_then_exact() {
    let source = "
PROGRAM main
  VAR
    t : LTIME;
  END_VAR
  t := LTIME#213503D23H34M33S709MS551US615NS;
END_PROGRAM
";
    assert_run_with(
        source,
        &CompilerOptions::from_profile(ironplc_parser::options::Profile::TwinCat),
        &[("t", Duration::nanoseconds_i128(LARGEST_TWINCAT_LTIME_NS))],
    );
}
