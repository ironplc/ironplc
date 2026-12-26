//! End-to-end tests for the storage of `LTIME` (ADR-0087): a 64-bit count of
//! nanoseconds, signed under `signed-ns` and unsigned under `unsigned-ns`.
//!
//! The values are read back exactly, so a `TIME` widened to an `LTIME` is
//! scaled by 10^6, and an unsigned `LTIME` past 2^63 ns compares and divides
//! as unsigned.

use ironplc_parser::options::{CompilerOptions, Dialect, LtimeStorage};
use rstest::rstest;

use crate::common::{Snapshot, Value};

fn options(storage: LtimeStorage) -> CompilerOptions {
    CompilerOptions {
        policy_ltime_storage: storage,
        ..CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3)
    }
}

fn run(body: &str, storage: LtimeStorage) -> Snapshot {
    let source = format!(
        "
PROGRAM main
  VAR
    t : TIME;
    lt : LTIME;
    lt2 : LTIME;
    n : LINT;
    u : ULINT;
    b : BOOL;
  END_VAR
  {body}
END_PROGRAM
"
    );
    Snapshot::run(&source, &options(storage))
}

/// Nanoseconds as the value a duration variable reads back as.
fn ns(count: i128) -> Value {
    Value::Duration(time::Duration::nanoseconds_i128(count))
}

#[rstest]
#[case::part_below_millisecond("lt := LTIME#1.000002ms;", "lt", ns(1_000_002))]
#[case::time_widened("t := T#1500ms; lt := t;", "lt", ns(1_500_000_000))]
#[case::negative_time_widened("t := T#-2ms; lt := t;", "lt", ns(-2_000_000))]
#[case::ltime_plus_time("lt := LTIME#0.5ms + T#2ms;", "lt", ns(2_500_000))]
#[case::ltime_to_lint_counts_nanoseconds(
    "n := LTIME_TO_LINT(LTIME#1ms);",
    "n",
    Value::Int(1_000_000)
)]
#[case::largest_signed(
    "lt := LTIME#106751d23h47m16s854.775807ms;",
    "lt",
    ns(i128::from(i64::MAX))
)]
fn end_to_end_when_signed_ltime_then_nanoseconds_exact(
    #[case] body: &str,
    #[case] name: &str,
    #[case] expected: Value,
) {
    assert_eq!(
        run(body, LtimeStorage::SignedNanoseconds).read(name),
        expected
    );
}

const LARGEST_UNSIGNED: i128 = 18_446_744_073_709_551_615;

#[rstest]
#[case::largest_unsigned(
    "lt := LTIME#213503d23h34m33s709.551615ms;",
    "lt",
    ns(LARGEST_UNSIGNED)
)]
#[case::time_widened("t := T#1500ms; lt := t;", "lt", ns(1_500_000_000))]
// Past 2^63 ns, a signed comparison would read the count as negative.
#[case::compares_as_unsigned(
    "lt := LTIME#213503d23h34m33s709.551615ms; b := lt > LTIME#1d;",
    "b",
    Value::Bool(true)
)]
#[case::divides_as_unsigned(
    "lt := LTIME#213503d23h34m33s709.551614ms; lt2 := lt / 2;",
    "lt2",
    ns(LARGEST_UNSIGNED / 2)
)]
#[case::ltime_to_ulint(
    "lt := LTIME#213503d23h34m33s709.551615ms; u := LTIME_TO_ULINT(lt);",
    "u",
    Value::Int(LARGEST_UNSIGNED)
)]
fn end_to_end_when_unsigned_ltime_then_nanoseconds_exact(
    #[case] body: &str,
    #[case] name: &str,
    #[case] expected: Value,
) {
    assert_eq!(
        run(body, LtimeStorage::UnsignedNanoseconds).read(name),
        expected
    );
}
