//! Duration and date literal spec-conformance tests.

use super::common::*;

#[rstest]
#[case::lower_t_lower("t#5s")]
#[case::upper_t_lower("T#5s")]
#[case::keyword_upper("TIME#5s")]
#[case::keyword_lower("time#5s")]
#[case::keyword_mixed("Time#5s")]
fn duration_spec_req_tl_002_prefix_case_insensitive(#[case] literal: &str) {
    // REQ-TL-002: prefix is recognized case-insensitively.
    let source = duration_program(literal);
    let result = parse_program(&source, &FileId::default(), &CompilerOptions::default());
    assert!(
        result.is_ok(),
        "parse failed for {literal}: {:?}",
        result.err()
    );
}

#[rstest]
#[case::picoseconds("T#5ps")]
#[case::weeks("T#5w")]
fn duration_spec_req_tl_010_unsupported_unit_rejected(#[case] literal: &str) {
    // REQ-TL-010: units outside {d, h, m, s, ms, us, ns} are parse errors,
    // whatever the flags.
    let source = duration_program(literal);
    let options = CompilerOptions {
        allow_sub_millisecond_units: true,
        ..CompilerOptions::default()
    };
    let result = parse_program(&source, &FileId::default(), &options);
    assert!(result.is_err(), "expected parse error for {literal}");
}

#[rstest]
#[case::us("T#5us")]
#[case::ns("T#5NS")]
fn duration_spec_req_tl_013_sub_millisecond_unit_when_flag_off_then_p0013(#[case] literal: &str) {
    // REQ-TL-013: without the flag, `us` and `ns` are reported as the
    // flag's own problem, not as a syntax error.
    let source = duration_program(literal);
    let result = parse_program(&source, &FileId::default(), &CompilerOptions::default());
    assert_eq!("P0013", result.unwrap_err().code);
}

#[rstest]
#[case::us("T#5us", Duration::microseconds(5))]
#[case::ns("T#5ns", Duration::nanoseconds(5))]
#[case::upper("T#5US7NS", Duration::nanoseconds(5_007))]
#[case::fixed_point_us("LTIME#100.1us", Duration::nanoseconds(100_100))]
#[case::compound(
    "LTIME#1000D15H23M12S34MS2US44NS",
    Duration::days(1000)
        + Duration::hours(15)
        + Duration::minutes(23)
        + Duration::seconds(12)
        + Duration::milliseconds(34)
        + Duration::microseconds(2)
        + Duration::nanoseconds(44)
)]
#[case::largest_twincat_ltime(
    "LTIME#213503D23H34M33S709MS551US615NS",
    Duration::nanoseconds(i64::MAX) + Duration::nanoseconds(i64::MAX) + Duration::nanoseconds(1)
)]
#[case::underscore("T#1ms_2us_3ns", Duration::nanoseconds(1_002_003))]
fn duration_spec_req_tl_014_sub_millisecond_unit_when_flag_on_then_exact(
    #[case] literal: &str,
    #[case] expected: Duration,
) {
    // REQ-TL-014: with the flag, `us` and `ns` parts are summed into the
    // literal without loss.
    let source = duration_program(literal);
    let options = CompilerOptions {
        allow_sub_millisecond_units: true,
        allow_long_time_types: true,
        ..CompilerOptions::default()
    };
    let library = parse_program(&source, &FileId::default(), &options);
    assert!(library.is_ok(), "{literal}: {:?}", library.err());
    assert_eq!(extract_duration(&library.unwrap()).interval, expected);
}

#[rstest]
#[case::ns_before_us("T#1ns2us")]
#[case::us_before_ms("T#1us2ms")]
#[case::fixed_point_before_ns("T#1.5us2ns")]
fn parse_when_sub_millisecond_units_out_of_order_then_error(#[case] literal: &str) {
    let source = duration_program(literal);
    let options = CompilerOptions {
        allow_sub_millisecond_units: true,
        ..CompilerOptions::default()
    };
    let result = parse_program(&source, &FileId::default(), &options);
    assert!(result.is_err(), "{literal} parsed");
}

#[rstest]
#[case::s("T#5S", Duration::seconds(5))]
#[case::ms("T#100MS", Duration::milliseconds(100))]
#[case::h("T#1H", Duration::hours(1))]
#[case::d("T#1D", Duration::days(1))]
#[case::m("T#30M", Duration::minutes(30))]
fn duration_spec_req_tl_011_unit_suffix_uppercase_accepted(
    #[case] literal: &str,
    #[case] expected: Duration,
) {
    // REQ-TL-011: unit suffixes are case-insensitive.
    let source = duration_program(literal);
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    assert_eq!(extract_duration(&library).interval, expected);
}

#[rstest]
#[case::ms_capital_m("T#500Ms", Duration::milliseconds(500))]
#[case::ms_capital_s("T#500mS", Duration::milliseconds(500))]
fn duration_spec_req_tl_011_unit_suffix_mixed_case_accepted(
    #[case] literal: &str,
    #[case] expected: Duration,
) {
    // REQ-TL-011: mixed-case unit suffixes parse identically to lowercase.
    let source = duration_program(literal);
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    assert_eq!(extract_duration(&library).interval, expected);
}

#[test]
fn duration_spec_req_tl_012_ms_matched_before_m() {
    // REQ-TL-012: `T#100ms` is 100 milliseconds, not 100 minutes.
    let source = duration_program("T#100ms");
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    assert_eq!(
        extract_duration(&library).interval,
        Duration::milliseconds(100)
    );
}

#[test]
fn duration_spec_req_tl_021_compound_interval() {
    // REQ-TL-021: compound interval with parts in descending magnitude.
    let source = duration_program("T#1d2h30m15s500ms");
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let expected = Duration::days(1)
        + Duration::hours(2)
        + Duration::minutes(30)
        + Duration::seconds(15)
        + Duration::milliseconds(500);
    assert_eq!(extract_duration(&library).interval, expected);
}

#[rstest]
#[case::lower("T#1d_2h_30m_5s_100ms")]
#[case::upper("T#1D_2H_30M_5S_100MS")]
fn duration_spec_req_tl_022_compound_with_underscore(#[case] literal: &str) {
    // REQ-TL-022: optional `_` separator in compound intervals.
    let source = duration_program(literal);
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let expected = Duration::days(1)
        + Duration::hours(2)
        + Duration::minutes(30)
        + Duration::seconds(5)
        + Duration::milliseconds(100);
    assert_eq!(extract_duration(&library).interval, expected);
}

#[test]
fn duration_spec_req_tl_023_negative_duration() {
    // REQ-TL-023: optional leading `-` negates the interval.
    let source = duration_program("T#-5s");
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    assert_eq!(extract_duration(&library).interval, Duration::seconds(-5));
}

#[rstest]
#[case("D#2026-01-01")]
#[case("d#2026-01-01")]
fn date_prefix_case_insensitive(#[case] literal: &str) {
    // `contextual_keyword("D")` matches the prefix in any case.
    let source = format!(
        "FUNCTION fun:DATE\nVAR\n    dv : DATE := {literal};\nEND_VAR\nfun := dv;\nEND_FUNCTION"
    );
    let result = parse_program(&source, &FileId::default(), &CompilerOptions::default());
    assert!(
        result.is_ok(),
        "parse failed for {literal}: {:?}",
        result.err()
    );
}

// The literals of #1814, and the forms the compound grammar allows: skipped
// units, a fixed-point last part, and `_` between parts.
#[rstest]
#[case::minutes_seconds("T#1m30s", Duration::minutes(1) + Duration::seconds(30))]
#[case::hours_minutes("T#2h3m", Duration::hours(2) + Duration::minutes(3))]
#[case::seconds_millis("T#4s5ms", Duration::seconds(4) + Duration::milliseconds(5))]
#[case::days_hours("T#1d2h", Duration::days(1) + Duration::hours(2))]
#[case::four_parts(
    "T#1h2m3s4ms",
    Duration::hours(1) + Duration::minutes(2) + Duration::seconds(3) + Duration::milliseconds(4)
)]
#[case::underscore("T#1h_30m", Duration::hours(1) + Duration::minutes(30))]
#[case::structured_text_basics("T#1h30m", Duration::hours(1) + Duration::minutes(30))]
#[case::skipped_units("T#1d30m", Duration::days(1) + Duration::minutes(30))]
#[case::fixed_point_last("T#1m1.5s", Duration::minutes(1) + Duration::milliseconds(1500))]
#[case::underscore_in_later_number("T#1m1_000ms", Duration::minutes(1) + Duration::seconds(1))]
#[case::integer_before_fixed_point_last(
    "T#1h1_0.5m",
    Duration::hours(1) + Duration::seconds(630)
)]
#[case::long_prefix("TIME#1m30s", Duration::minutes(1) + Duration::seconds(30))]
#[case::negative("T#-1m30s", -(Duration::minutes(1) + Duration::seconds(30)))]
fn parse_when_compound_duration_then_sum_of_parts(
    #[case] literal: &str,
    #[case] expected: Duration,
) {
    let source = duration_program(literal);
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default());
    assert!(library.is_ok(), "{literal}: {:?}", library.err());
    assert_eq!(extract_duration(&library.unwrap()).interval, expected);
}

#[rstest]
#[case::ascending_units("T#30m1h")]
#[case::repeated_unit("T#1m1m")]
#[case::fixed_point_before_last("T#1.5h30m")]
#[case::whole_fixed_point_before_last("T#1.0h30m")]
fn parse_when_compound_duration_malformed_then_error(#[case] literal: &str) {
    let source = duration_program(literal);
    let result = parse_program(&source, &FileId::default(), &CompilerOptions::default());
    assert!(result.is_err(), "{literal} parsed");
}
