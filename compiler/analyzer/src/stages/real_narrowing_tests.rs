//! `--allow-implicit-real-narrowing` accepts an `LREAL` where a `REAL` is
//! stored (ADR-0083).

use crate::test_helpers::analysis_codes;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;
use spec_test_macro::spec_test;

/// A program with `statement` among variables and callables that store a
/// `REAL`, and whose variables are declared with `declarations` too.
fn program(declarations: &str, statement: &str) -> String {
    format!(
        "TYPE
  TS : STRUCT r : REAL; END_STRUCT;
  Speed : REAL;
END_TYPE
FUNCTION f : REAL
VAR_INPUT x : REAL; END_VAR
VAR_OUTPUT q : LREAL; END_VAR
q := x; f := x;
END_FUNCTION
FUNCTION g : LREAL
VAR_INPUT x : LREAL; END_VAR
g := x;
END_FUNCTION
FUNCTION h : REAL
VAR_IN_OUT v : REAL; END_VAR
h := v;
END_FUNCTION
FUNCTION_BLOCK b
VAR_INPUT x : REAL; END_VAR
VAR_OUTPUT q : LREAL; END_VAR
METHOD m : REAL
VAR_INPUT x : REAL; END_VAR
m := x;
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK c
VAR_IN_OUT v : REAL; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR CONSTANT
  SMALL : LREAL := 0.1; LARGE : LREAL := 1.0E300; PREFIXED : LREAL := LREAL#1.0E300;
END_VAR
VAR
  r : REAL; l : LREAL; i : INT; d : DINT; ld : LINT; t : BOOL;
  s : TS; a : ARRAY[0..1] OF REAL; sp : Speed; pr : REF_TO REAL;
  fb : b; fc : c; {declarations}
END_VAR
{statement}
END_PROGRAM"
    )
}

/// The dialect that accepts the most, so that what the tests see rejected is
/// rejected by the rule and not by the dialect.
fn without_flag() -> CompilerOptions {
    CompilerOptions {
        allow_ref_to: true,
        ..CompilerOptions::from_dialect(Dialect::Codesys)
    }
}

fn with_flag() -> CompilerOptions {
    CompilerOptions {
        allow_implicit_real_narrowing: true,
        ..without_flag()
    }
}

#[spec_test(REQ_IC_analyzer_145)]
#[rstest]
#[case::assignment("r := l;", Problem::AssignmentTypeMismatch)]
#[case::array_element("a[1] := l;", Problem::AssignmentTypeMismatch)]
#[case::field("s.r := l;", Problem::AssignmentTypeMismatch)]
#[case::alias("sp := l;", Problem::AssignmentTypeMismatch)]
#[case::dereference("pr^ := l;", Problem::AssignmentTypeMismatch)]
#[case::operation("r := l * r;", Problem::AssignmentTypeMismatch)]
#[case::literal("r := LREAL#0.1;", Problem::AssignmentTypeMismatch)]
#[case::argument("r := f(l);", Problem::FunctionCallArgTypeMismatch)]
#[case::standard_argument("i := REAL_TO_INT(l);", Problem::FunctionCallArgTypeMismatch)]
#[case::method_argument("r := fb.m(l);", Problem::FunctionCallArgTypeMismatch)]
#[case::block_input("fb(x := l);", Problem::FunctionCallArgTypeMismatch)]
#[case::output("r := f(x := r, q => r);", Problem::AssignmentTypeMismatch)]
#[case::block_output("fb(q => r);", Problem::AssignmentTypeMismatch)]
#[case::result("r := g(l);", Problem::FunctionCallReturnTypeMismatch)]
#[case::standard_result("r := SQRT(l);", Problem::FunctionCallReturnTypeMismatch)]
fn analyze_when_lreal_stored_in_real_then_ok_only_with_flag(
    #[case] statement: &str,
    #[case] without: Problem,
) {
    let program = program("", statement);
    let codes = analysis_codes(&program, &with_flag());
    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(analysis_codes(&program, &without_flag()), [without.code()]);
}

#[spec_test(REQ_IC_analyzer_145)]
#[test]
fn analyze_when_lreal_constant_initializes_real_then_ok_only_with_flag() {
    let program = program("v : REAL := SMALL;", "");
    let codes = analysis_codes(&program, &with_flag());
    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(
        analysis_codes(&program, &without_flag()),
        [Problem::InitializerTypeMismatch.code()]
    );
}

#[spec_test(REQ_IC_analyzer_146)]
#[rstest]
#[case::real_to_integer("i := r;", Problem::AssignmentTypeMismatch)]
#[case::lreal_to_integer("i := l;", Problem::AssignmentTypeMismatch)]
#[case::integer_to_real("r := d;", Problem::AssignmentTypeMismatch)]
#[case::long_integer_to_real("r := ld;", Problem::AssignmentTypeMismatch)]
#[case::boolean("r := t;", Problem::AssignmentTypeMismatch)]
#[case::in_out("r := h(l);", Problem::FunctionCallInOutArgTypeMismatch)]
#[case::block_in_out("fc(v := l);", Problem::FunctionCallInOutArgTypeMismatch)]
fn analyze_when_flag_and_not_a_stored_lreal_then_error(
    #[case] statement: &str,
    #[case] expected: Problem,
) {
    assert_eq!(
        analysis_codes(&program("", statement), &with_flag()),
        [expected.code()]
    );
}

#[spec_test(REQ_IC_analyzer_147)]
#[rstest]
#[case::assignment("", "r := LREAL#1.0E300;")]
#[case::negated("", "r := -LREAL#1.0E300;")]
#[case::parenthesized("", "r := (LREAL#1.0E300);")]
#[case::computed("", "r := LREAL#1.0E30 * LREAL#1.0E30;")]
#[case::array_element("", "a[1] := LREAL#1.0E300;")]
#[case::field("", "s.r := LREAL#1.0E300;")]
#[case::argument("", "r := f(LREAL#1.0E300);")]
#[case::standard_argument("", "i := REAL_TO_INT(LREAL#1.0E300);")]
#[case::method_argument("", "r := fb.m(LREAL#1.0E300);")]
#[case::block_input("", "fb(x := LREAL#1.0E300);")]
#[case::initial_value_from_constant("v : REAL := LARGE;", "")]
#[case::initial_value_from_prefixed_constant("v : REAL := PREFIXED;", "")]
fn analyze_when_flag_and_constant_beyond_real_then_p2040(
    #[case] declarations: &str,
    #[case] statement: &str,
) {
    assert_eq!(
        analysis_codes(&program(declarations, statement), &with_flag()),
        [Problem::RealLiteralOutOfRange.code()]
    );
}

/// ADR-0083: a program asks for the conversion by name.
#[test]
fn from_dialect_when_each_dialect_then_implicit_real_narrowing_off() {
    for dialect in Dialect::ALL {
        let options = CompilerOptions::from_dialect(*dialect);
        assert!(!options.allow_implicit_real_narrowing, "{dialect}");
    }
}
