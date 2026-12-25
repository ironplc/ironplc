//! `--allow-implicit-integer-conversion` accepts any integer or bit string
//! where another is stored (ADR-0079).

use crate::test_helpers::analysis_codes;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;
use spec_test_macro::spec_test;

/// A program with `statement` among variables and callables of the integer
/// and bit string types.
fn program(statement: &str) -> String {
    format!(
        "FUNCTION f : INT
VAR_INPUT x : INT; END_VAR
VAR_OUTPUT q : DINT; END_VAR
q := x; f := x;
END_FUNCTION
FUNCTION g : DINT
VAR_IN_OUT v : INT; END_VAR
g := v;
END_FUNCTION
FUNCTION_BLOCK b
VAR_INPUT x : INT; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK c
VAR_IN_OUT v : INT; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR
  s : SINT; i : INT; d : DINT; l : LINT; ud : UDINT;
  w : WORD; dw : DWORD; t : BOOL; r : REAL; fb : b; fc : c;
END_VAR
{statement}
END_PROGRAM"
    )
}

fn with_flag() -> CompilerOptions {
    CompilerOptions {
        allow_implicit_integer_conversion: true,
        ..CompilerOptions::default()
    }
}

#[spec_test(REQ_IC_analyzer_141)]
#[rstest]
#[case::narrowing("i := d;", Problem::AssignmentTypeMismatch)]
#[case::sign("ud := d;", Problem::AssignmentTypeMismatch)]
#[case::bit_string("w := dw;", Problem::AssignmentTypeMismatch)]
#[case::to_bit_string("w := l;", Problem::AssignmentTypeMismatch)]
#[case::argument("i := f(d);", Problem::FunctionCallArgTypeMismatch)]
#[case::standard_argument("r := INT_TO_REAL(d);", Problem::FunctionCallArgTypeMismatch)]
#[case::block_input("fb(x := l);", Problem::FunctionCallArgTypeMismatch)]
#[case::output("i := f(x := i, q => i);", Problem::AssignmentTypeMismatch)]
#[case::result("s := f(i);", Problem::FunctionCallReturnTypeMismatch)]
fn analyze_when_integer_stored_in_other_integer_then_ok_only_with_flag(
    #[case] statement: &str,
    #[case] without: Problem,
) {
    let program = program(statement);
    let codes = analysis_codes(&program, &with_flag());
    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(
        analysis_codes(&program, &CompilerOptions::default()),
        [without.code()]
    );
}

#[spec_test(REQ_IC_analyzer_142)]
#[rstest]
#[case::bool("i := t;", Problem::AssignmentTypeMismatch)]
#[case::to_bool("t := i;", Problem::AssignmentTypeMismatch)]
#[case::real("i := r;", Problem::AssignmentTypeMismatch)]
#[case::in_out("d := g(d);", Problem::FunctionCallInOutArgTypeMismatch)]
#[case::block_in_out("fc(v := d);", Problem::FunctionCallInOutArgTypeMismatch)]
#[case::operands("t := d < ud;", Problem::OperatorOperandTypeMismatch)]
#[case::constant("i := DINT#100000;", Problem::ConstantOverflow)]
fn analyze_when_flag_and_not_a_stored_integer_then_error(
    #[case] statement: &str,
    #[case] expected: Problem,
) {
    assert_eq!(
        analysis_codes(&program(statement), &with_flag()),
        [expected.code()]
    );
}

/// ADR-0079: a program asks for the conversion by name.
#[test]
fn from_dialect_when_each_dialect_then_implicit_integer_conversion_off() {
    for dialect in Dialect::ALL {
        let options = CompilerOptions::from_dialect(*dialect);
        assert!(!options.allow_implicit_integer_conversion, "{dialect}");
    }
}
