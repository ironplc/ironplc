//! Tests for a constant assigned to the result of a function or method whose
//! return type is a subrange spelled in place (`--allow-subrange-return-type`):
//! the constant is checked against the subrange, as it is for a named
//! subrange or a variable declared with one. The form is a CODESYS and
//! TwinCAT extension, so each case runs in both dialects.

use crate::test_helpers::{codes, rule_codes_after_conversions};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;

/// No problems.
const OK: &[Problem] = &[];
/// One constant outside its type's range.
const OVERFLOW: &[Problem] = &[Problem::ConstantOverflow];

#[rstest]
#[case::function_in_range("FUNCTION F : UINT(0..10)\nF := 10;\nEND_FUNCTION\n", OK)]
#[case::function_above("FUNCTION F : UINT(0..10)\nF := 11;\nEND_FUNCTION\n", OVERFLOW)]
#[case::function_below("FUNCTION F : INT(5..10)\nF := 4;\nEND_FUNCTION\n", OVERFLOW)]
#[case::method_above(
    "FUNCTION_BLOCK FB\nMETHOD M : UINT(0..10)\nM := 11;\nEND_METHOD\nEND_FUNCTION_BLOCK\n",
    OVERFLOW
)]
#[case::constant_bound(
    "VAR_GLOBAL CONSTANT MaxN : UINT := 10; END_VAR\nFUNCTION F : UINT(0..MaxN)\nF := 11;\nEND_FUNCTION\n",
    OVERFLOW
)]
fn apply_when_subrange_result_assigned_constant_then_checked_against_range(
    #[case] program: &str,
    #[case] expected: &[Problem],
    #[values(Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    assert_eq!(
        rule_codes_after_conversions(
            super::apply,
            program,
            &CompilerOptions::from_dialect(dialect)
        ),
        codes(expected)
    );
}
