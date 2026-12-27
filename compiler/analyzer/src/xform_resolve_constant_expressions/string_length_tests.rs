//! Tests of a string length written as a constant expression
//! (`STRING[N * 2]`): what does not reduce to a length, and the flag.

use super::*;
use crate::test_helpers::diagnostic_codes;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::Dialect;
use ironplc_parser::parse_program;
use rstest::rstest;

/// The problems `apply` reports for a string of the given length, where `N`
/// is the constant 4.
fn reported(length: &str, options: &CompilerOptions) -> Vec<String> {
    let source = format!(
        "
PROGRAM main
VAR CONSTANT
    N : INT := 4;
END_VAR
VAR
    n : INT;
    s : STRING[{length}];
END_VAR
END_PROGRAM"
    );
    let library = parse_program(&source, &FileId::default(), options).unwrap();
    let diagnostics = apply(library, options).unwrap().1;
    diagnostic_codes(&diagnostics)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[rstest]
#[case::negative("N - 5")]
#[case::division("N / 2")]
#[case::function("ABS(N)")]
#[case::sizeof("SIZEOF(INT)")]
#[case::real("N * 1.5")]
fn apply_when_length_is_not_a_constant_length_then_p4140(#[case] length: &str) {
    let rusty = CompilerOptions::from_dialect(Dialect::Rusty);
    assert_eq!(
        reported(length, &rusty),
        [Problem::StringLengthNotConstantExpression.code()]
    );
}

#[test]
fn apply_when_length_names_no_constant_then_p4030() {
    let rusty = CompilerOptions::from_dialect(Dialect::Rusty);
    assert_eq!(
        reported("missing * 2", &rusty),
        [Problem::UndefinedConstantReference.code()]
    );
}

/// The flag for a constant's name as a length does not cover an expression.
#[rstest]
#[case::strict(CompilerOptions::default())]
#[case::ed3(CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3))]
#[case::name_flag_only(CompilerOptions {
    allow_constant_type_params: true,
    ..CompilerOptions::default()
})]
fn apply_when_length_is_expression_and_flag_disabled_then_p4139(#[case] options: CompilerOptions) {
    assert_eq!(
        reported("N * 2", &options),
        [Problem::StringLengthExpressionNotAllowed.code()]
    );
}
