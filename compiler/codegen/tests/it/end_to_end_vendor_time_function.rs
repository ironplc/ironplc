//! End-to-end tests for the vendor function `TIME()`, which the `codesys`,
//! `twincat` and `rusty` base sets declare.

use ironplc_container::{FLAG_HAS_SYSTEM_TIME_OF_DAY, FLAG_HAS_SYSTEM_UPTIME};
use ironplc_parser::options::{BaseSetName, CompilerOptions, Profile};
use rstest::rstest;

use crate::common::{parse_and_compile, run_scans, Duration};

const HOUR: u64 = 3_600;

/// Reads `TIME()` in every scan, and the time since the first scan.
const INTERVAL: &str = "
PROGRAM main
VAR
  started : BOOL;
  start, now, elapsed : TIME;
END_VAR
  now := TIME();
  IF NOT started THEN
    start := now;
    started := TRUE;
  END_IF;
  elapsed := now - start;
END_PROGRAM
";

fn seconds(count: u64) -> std::time::Duration {
    std::time::Duration::from_secs(count)
}

fn micros(count: u64) -> u64 {
    count * 1_000_000
}

/// Under `codesys` and `twincat`, `TIME()` is the uptime, whatever the time of
/// day.
#[spec_test_macro::spec_test(REQ_BSD_codegen_006)]
#[rstest]
#[case::codesys(Profile::Codesys)]
#[case::twincat(Profile::TwinCat)]
fn end_to_end_when_codesys_or_twincat_time_then_uptime(#[case] profile: Profile) {
    run_scans(
        INTERVAL,
        &CompilerOptions::from_profile(profile),
        |session| {
            session.set_start_time_of_day(seconds(10 * HOUR));

            session.scan(micros(2)).unwrap();
            assert_eq!(session.read("now"), Duration::seconds(2));

            session.scan(micros(7)).unwrap();
            assert_eq!(session.read("now"), Duration::seconds(7));
            assert_eq!(session.read("elapsed"), Duration::seconds(5));
        },
    );
}

/// Under `rusty`, `TIME()` is the time since midnight.
#[spec_test_macro::spec_test(REQ_BSD_codegen_007)]
fn end_to_end_when_rusty_time_then_time_since_midnight() {
    let options = CompilerOptions::from_profile(Profile::Rusty);
    run_scans(INTERVAL, &options, |session| {
        session.set_start_time_of_day(seconds(10 * HOUR));

        session.scan(micros(2)).unwrap();
        assert_eq!(session.read("now"), Duration::seconds(36_002));

        session.scan(micros(7)).unwrap();
        assert_eq!(session.read("now"), Duration::seconds(36_007));
        assert_eq!(session.read("elapsed"), Duration::seconds(5));
    });
}

/// At midnight, `TIME()` starts again at zero, so an interval across midnight
/// is a day short: as an unsigned `TIME` (ADR-0088), it wraps to 2^32 ms
/// less the shortfall.
#[spec_test_macro::spec_test(REQ_BSD_codegen_007)]
fn end_to_end_when_rusty_time_passes_midnight_then_starts_at_zero() {
    let options = CompilerOptions::from_profile(Profile::Rusty);
    run_scans(INTERVAL, &options, |session| {
        session.set_start_time_of_day(seconds(24 * HOUR - 1));

        session.scan(0).unwrap();
        assert_eq!(session.read("now"), Duration::seconds(86_399));

        session.scan(micros(3)).unwrap();
        assert_eq!(session.read("now"), Duration::seconds(2));
        assert_eq!(
            session.read("elapsed"),
            Duration::milliseconds((1 << 32) + (3 - 86_400) * 1_000)
        );
    });
}

/// The host that sets no time of day runs the program from midnight.
#[test]
fn end_to_end_when_rusty_time_and_no_time_of_day_set_then_starts_at_midnight() {
    let options = CompilerOptions::from_profile(Profile::Rusty);
    run_scans(INTERVAL, &options, |session| {
        session.scan(micros(4)).unwrap();
        assert_eq!(session.read("now"), Duration::seconds(4));
    });
}

/// Under `codesys` a `TIME` is unsigned milliseconds (ADR-0088), so the
/// uptime past 2^31 ms, where a signed `TIME` would turn negative, is
/// positive, and the difference of two results is the time between them.
#[test]
fn end_to_end_when_time_passes_signed_range_then_positive_and_difference_is_the_interval() {
    let options = CompilerOptions::from_profile(Profile::Codesys);
    run_scans(INTERVAL, &options, |session| {
        let last_ms = i32::MAX as u64;
        session.scan((last_ms - 499) * 1_000).unwrap();
        session.scan((last_ms + 501) * 1_000).unwrap();

        let past_signed_range = i64::from(i32::MAX) + 501;
        assert_eq!(
            session.read("now"),
            Duration::milliseconds(past_signed_range)
        );
        assert_eq!(session.read("elapsed"), Duration::seconds(1));
    });
}

/// Every call in one scan gives one value.
#[spec_test_macro::spec_test(REQ_BSD_codegen_008)]
#[rstest]
#[case::codesys(Profile::Codesys)]
#[case::twincat(Profile::TwinCat)]
#[case::rusty(Profile::Rusty)]
fn end_to_end_when_time_called_twice_in_a_scan_then_same_value(#[case] profile: Profile) {
    let source = "
PROGRAM main
VAR
  first, second : TIME;
  n, sum : DINT;
END_VAR
  first := TIME();
  FOR n := 1 TO 1000 DO sum := sum + n; END_FOR;
  second := TIME();
END_PROGRAM
";
    run_scans(source, &CompilerOptions::from_profile(profile), |session| {
        session.scan(micros(9)).unwrap();
        assert_eq!(session.read("first"), Duration::seconds(9));
        assert_eq!(session.read("second"), Duration::seconds(9));
    });
}

/// REQ-BSD-analyzer-026: a base set's `TIME` compiles under a dialect whose
/// flags declare none of the compiler's globals, and that keeps `TIME` a
/// keyword.
#[rstest]
#[case::codesys(BaseSetName::Codesys, FLAG_HAS_SYSTEM_UPTIME)]
#[case::twincat(BaseSetName::TwinCat, FLAG_HAS_SYSTEM_UPTIME)]
#[case::rusty(BaseSetName::Rusty, FLAG_HAS_SYSTEM_TIME_OF_DAY)]
fn compile_when_base_set_under_iec_dialect_then_only_its_globals(
    #[case] base_set: BaseSetName,
    #[case] flag: u8,
) {
    let options = CompilerOptions {
        base_set,
        ..CompilerOptions::default()
    };
    let source = "PROGRAM main VAR x : INT; END_VAR x := 1; END_PROGRAM";

    let container = parse_and_compile(source, &options);

    let system = FLAG_HAS_SYSTEM_UPTIME | FLAG_HAS_SYSTEM_TIME_OF_DAY;
    assert_eq!(container.header.flags & system, flag);
}

/// The time of day takes the first slot when it is the only system global.
#[test]
fn end_to_end_when_time_of_day_without_uptime_then_time_since_midnight() {
    let options = CompilerOptions {
        base_set: BaseSetName::Rusty,
        allow_time_as_function_name: true,
        ..CompilerOptions::default()
    };
    run_scans(INTERVAL, &options, |session| {
        session.set_start_time_of_day(seconds(HOUR));
        session.scan(micros(1)).unwrap();
        assert_eq!(session.read("now"), Duration::seconds(3_601));
    });
}
