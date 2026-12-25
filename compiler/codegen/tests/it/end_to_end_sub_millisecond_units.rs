//! End-to-end tests for duration literals written with the `us` and `ns`
//! units (REQ-TL-014).
//!
//! `TIME` and `LTIME` both count whole milliseconds (ADR-0021), so the part of
//! a literal below a millisecond truncates, exactly as `T#1.5ms` does. These
//! tests pin that the millisecond count is exact: the `us`/`ns` parts are
//! summed before truncation, so `999us` plus `1000ns` carries into the next
//! millisecond rather than being dropped part by part.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::{assert_run_with, Duration};

#[rstest]
#[case::time_us("t : TIME;", "t := T#1ms500us;", Duration::milliseconds(1))]
#[case::time_carry("t : TIME;", "t := T#999us1000ns;", Duration::milliseconds(1))]
#[case::time_ns_only("t : TIME;", "t := T#999999ns;", Duration::ZERO)]
#[case::ltime_compound(
    "t : LTIME;",
    "t := LTIME#1000D15H23M12S34MS2US44NS;",
    Duration::milliseconds(86_455_392_034)
)]
// 2^64 - 1 nanoseconds, the largest TwinCAT LTIME: as a count of
// milliseconds it fits LTIME with room to spare.
#[case::ltime_largest_twincat(
    "t : LTIME;",
    "t := LTIME#213503D23H34M33S709MS551US615NS;",
    Duration::milliseconds(18_446_744_073_709)
)]
#[case::ltime_negative("t : LTIME;", "t := LTIME#-1ms500us;", Duration::milliseconds(-1))]
fn end_to_end_when_sub_millisecond_units_then_whole_milliseconds_stored(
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
