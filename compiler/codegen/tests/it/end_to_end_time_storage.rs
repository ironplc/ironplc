//! End-to-end tests for the storage of `TIME` (ADR-0088): a 32-bit count of
//! milliseconds, signed under `signed-ms` and unsigned under `unsigned-ms`.
//!
//! Under `unsigned-ms` a `TIME` reaches TwinCAT's maximum,
//! `T#49D17H2M47S295MS`, and past 2^31 ms it compares, divides and widens to
//! an `LTIME` as unsigned.

use ironplc_parser::options::{CompilerOptions, Dialect, TimeStorage};
use rstest::rstest;

use crate::common::{Snapshot, Value};

fn run(body: &str, storage: TimeStorage) -> Snapshot {
    let source = format!(
        "
PROGRAM main
  VAR
    t : TIME;
    t2 : TIME;
    lt : LTIME;
    u : UDINT;
    b : BOOL;
  END_VAR
  {body}
END_PROGRAM
"
    );
    let options = CompilerOptions {
        policy_time_storage: storage,
        ..CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3)
    };
    Snapshot::run(&source, &options)
}

fn ms(count: i64) -> Value {
    Value::Duration(time::Duration::milliseconds(count))
}

/// 2^32 - 1 ms, the largest unsigned `TIME`.
const LARGEST: i64 = 4_294_967_295;

#[rstest]
#[case::largest("t := T#49d17h2m47s295ms;", "t", ms(LARGEST))]
// Past 2^31 ms, a signed comparison would read the count as negative.
#[case::compares_as_unsigned("t := T#49d17h2m47s295ms; b := t > T#1d;", "b", Value::Bool(true))]
#[case::divides_as_unsigned("t := T#49d17h2m47s294ms; t2 := t / 2;", "t2", ms((LARGEST - 1) / 2))]
#[case::widens_to_ltime_unsigned(
    "t := T#49d17h2m47s295ms; lt := t;",
    "lt",
    Value::Duration(time::Duration::milliseconds(LARGEST))
)]
#[case::time_to_udint(
    "t := T#49d17h2m47s295ms; u := TIME_TO_UDINT(t);",
    "u",
    Value::Int(i128::from(LARGEST))
)]
fn end_to_end_when_unsigned_time_then_reaches_full_range(
    #[case] body: &str,
    #[case] name: &str,
    #[case] expected: Value,
) {
    assert_eq!(
        run(body, TimeStorage::UnsignedMilliseconds).read(name),
        expected
    );
}

#[rstest]
#[case::negative("t := T#-5s;", "t", ms(-5_000))]
#[case::compares_as_signed("t := T#-5s; b := t < T#0s;", "b", Value::Bool(true))]
#[case::widens_to_ltime_signed("t := T#-5s; lt := t;", "lt", Value::Duration(time::Duration::milliseconds(-5_000)))]
fn end_to_end_when_signed_time_then_negative_values_hold(
    #[case] body: &str,
    #[case] name: &str,
    #[case] expected: Value,
) {
    assert_eq!(
        run(body, TimeStorage::SignedMilliseconds).read(name),
        expected
    );
}
