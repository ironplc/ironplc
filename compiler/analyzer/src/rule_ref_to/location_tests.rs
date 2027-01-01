//! Where the reference rules report a problem: the operand as it is written,
//! whatever kind of expression it is. An operand without a location is
//! reported at the first character of a file with no name.

use crate::test_helpers::{diagnostic_codes, rule_diagnostics};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;

/// Asserts that `statement` reports `problem` alone, labelled at the text
/// `at`.
fn assert_reported_at(statement: &str, problem: Problem, at: &str) {
    let source = format!(
        "FUNCTION_BLOCK Counter
VAR
value : INT;
END_VAR
METHOD Address : POINTER TO INT
Address := ADR(value);
END_METHOD
END_FUNCTION_BLOCK
TYPE IntPointer : POINTER TO INT; END_TYPE
FUNCTION Lookup : IntPointer
VAR_INPUT
p : IntPointer;
END_VAR
Lookup := p;
END_FUNCTION
FUNCTION_BLOCK Main
VAR
c : Counter;
p : POINTER TO INT;
pp : POINTER TO POINTER TO INT;
y : INT;
b : BOOL;
END_VAR
{statement}
END_FUNCTION_BLOCK"
    );
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let diagnostics = rule_diagnostics(super::apply, &source, &options);
    assert_eq!(diagnostic_codes(&diagnostics), [problem.code()]);
    let location = &diagnostics[0].primary.location;
    assert_eq!(&source[location.start..location.end], at);
}

#[rstest]
#[case::variable("y := p + 1;", "p")]
#[case::right_operand("y := 1 + p;", "p")]
#[case::parenthesized("y := (p) + 1;", "(p)")]
#[case::dereference("y := pp^ + 1;", "pp^")]
#[case::right_dereference("y := 1 + pp^;", "pp^")]
#[case::address_of("y := ADR(y) + 1;", "ADR(y)")]
#[case::function_call("y := Lookup(p := p) + 1;", "Lookup(p := p)")]
#[case::method_call("y := c.Address() + 1;", "c.Address()")]
#[case::this("b := (THIS + 1) = THIS;", "THIS")]
fn arithmetic_when_operand_is_reference_then_reported_at_operand(
    #[case] statement: &str,
    #[case] at: &str,
) {
    assert_reported_at(statement, Problem::ArithmeticOnReference, at);
}

#[rstest]
#[case::variable("b := p > pp^;", "p")]
#[case::dereference("b := pp^ > p;", "pp^")]
#[case::function_call("b := Lookup(p := p) > p;", "Lookup(p := p)")]
#[case::method_call("b := c.Address() > p;", "c.Address()")]
fn compare_when_ordering_references_then_reported_at_operand(
    #[case] statement: &str,
    #[case] at: &str,
) {
    assert_reported_at(statement, Problem::OrderingOnReference, at);
}

#[test]
fn ref_when_operand_is_direct_address_then_reported_at_address() {
    assert_reported_at(
        "p := ADR(%IX0.0);",
        Problem::RefOperandNotVariable,
        "%IX0.0",
    );
}
