use super::*;
use rstest::rstest;
use spec_test_macro::spec_test;

#[spec_test(REQ_TC_cli_003)]
#[rstest]
#[case::microseconds("250us", 250)]
#[case::milliseconds("500ms", 500_000)]
#[case::seconds("10s", 10_000_000)]
#[case::minutes("5m", 300_000_000)]
#[case::hours("2h", 7_200_000_000)]
#[case::several_units("1m30s", 90_000_000)]
fn parse_duration_when_numbers_with_units_then_their_sum(#[case] text: &str, #[case] micros: u64) {
    assert_eq!(parse_duration(text), Ok(Duration::from_micros(micros)));
}

#[rstest]
#[case::empty("")]
#[case::no_unit("10")]
#[case::no_number("s")]
#[case::unknown_unit("10d")]
#[case::fraction("1.5s")]
#[case::negative("-1s")]
#[case::space("1 s")]
#[case::zero("0s")]
#[case::past_range("18446744073709551615h")]
#[case::sum_past_range("18446744073709551615us1us")]
fn parse_duration_when_not_a_positive_duration_then_error(#[case] text: &str) {
    assert!(parse_duration(text).is_err());
}

#[rstest]
#[case::zero(0, "0 s")]
#[case::whole(90_000_000, "90 s")]
#[case::fraction(10_000, "0.01 s")]
#[case::microsecond(1_000_001, "1.000001 s")]
fn simulated_when_displayed_then_seconds(#[case] micros: u64, #[case] expected: &str) {
    assert_eq!(
        Simulated(Duration::from_micros(micros)).to_string(),
        expected
    );
}
