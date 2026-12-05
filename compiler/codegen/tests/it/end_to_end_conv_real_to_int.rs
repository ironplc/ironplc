//! End-to-end tests for real-to-integer type conversions (REQ-LOW-codegen-214).
//!
//! A conversion rounds to the nearest integer, and a value halfway between
//! two integers to the even one, as IEC 61131-3:2003 Table 22 footnote b
//! requires; its examples are the first cases below. The conversion matrix
//! (`end_to_end_conv_matrix.rs`) checks every pair against an oracle; these
//! tables pin the standard's examples and ties at each width and signedness.

use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::common::Snapshot;

/// REAL/LREAL -> integer conversions that read from a 32-bit slot.
#[rstest]
#[case::standard_above_half("REAL", "INT", "1.6", 2)]
#[case::standard_negative_above_half("REAL", "INT", "-1.6", -2)]
#[case::standard_tie_up("REAL", "INT", "1.5", 2)]
#[case::standard_negative_tie_up("REAL", "INT", "-1.5", -2)]
#[case::standard_below_half("REAL", "INT", "1.4", 1)]
#[case::standard_negative_below_half("REAL", "INT", "-1.4", -1)]
#[case::standard_tie_down("REAL", "INT", "2.5", 2)]
#[case::standard_negative_tie_down("REAL", "INT", "-2.5", -2)]
#[case::real_to_int("REAL", "INT", "3.14", 3)]
#[case::real_to_int_rounds_up("REAL", "INT", "3.7", 4)]
#[case::real_to_int_rounds_down_negative("REAL", "INT", "-3.7", -4)]
#[case::real_to_int_negative_tie_to_even("REAL", "INT", "-3.5", -4)]
#[case::lreal_to_int_tie_to_even("LREAL", "INT", "3.5", 4)]
#[case::real_to_dint_negative("REAL", "DINT", "-7.9", -8)]
#[case::real_to_sint("REAL", "SINT", "50.7", 51)]
#[case::lreal_to_dint_tie_to_even("LREAL", "DINT", "-0.5", 0)]
#[case::lreal_to_udint("LREAL", "UDINT", "1000.0", 1000)]
#[case::real_to_uint_tie_to_even("REAL", "UINT", "6.5", 6)]
#[case::lreal_to_udint_rounds_up("LREAL", "UDINT", "99.5", 100)]
fn end_to_end_real_to_int_i32(
    #[case] src: &str,
    #[case] tgt: &str,
    #[case] value: &str,
    #[case] expected: i32,
) {
    let source = format!(
        "
PROGRAM main
  VAR
    x : {src};
    y : {tgt};
  END_VAR
  x := {value};
  y := {src}_TO_{tgt}(x);
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &CompilerOptions::default());
    assert_eq!(snapshot.read_as::<i32>("y"), expected);
}

/// REAL/LREAL -> integer conversions that read from a 64-bit slot.
#[rstest]
#[case::lreal_to_lint("LREAL", "LINT", "99.9", 100)]
#[case::lreal_to_lint_tie_to_even("LREAL", "LINT", "-4.5", -4)]
#[case::real_to_ulint_tie_to_even("REAL", "ULINT", "7.5", 8)]
fn end_to_end_real_to_int_i64(
    #[case] src: &str,
    #[case] tgt: &str,
    #[case] value: &str,
    #[case] expected: i64,
) {
    let source = format!(
        "
PROGRAM main
  VAR
    x : {src};
    y : {tgt};
  END_VAR
  x := {value};
  y := {src}_TO_{tgt}(x);
END_PROGRAM
"
    );
    let snapshot = Snapshot::run(&source, &CompilerOptions::default());
    assert_eq!(snapshot.read_as::<i64>("y"), expected);
}
