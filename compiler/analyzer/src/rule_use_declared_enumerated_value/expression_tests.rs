//! Tests for enumerated values written with their type in an expression:
//! `c := E_Color#green`, `IF c = E_Color#red`, `F(c := E_Color#red)`. Such
//! a value names its enumeration whatever the expression needs, so it is
//! checked against that enumeration alone: `P2004` when the written type is
//! not an enumeration, and `P2006` when the value is not a member of it.

use crate::test_helpers::{codes, rule_codes};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use rstest::rstest;

/// The types the programs below use, declared after the program so that a
/// label points at the first occurrence of a name in the program.
const TYPES: &str = "
TYPE
  E_Color : (red, green);
  E_Paint : E_Color;
  MYINT : INT;
END_TYPE

FUNCTION F : BOOL
VAR_INPUT
  c : E_Color;
END_VAR
  F := TRUE;
END_FUNCTION";

/// A program whose body is `statement`.
fn in_body(statement: &str) -> String {
    format!(
        "
PROGRAM main
VAR
  c : E_Color;
  b : BOOL;
END_VAR
  {statement}
END_PROGRAM
{TYPES}"
    )
}

fn codes_of(program: &str) -> Vec<String> {
    rule_codes(super::apply, program, &CompilerOptions::default())
}

#[rstest]
#[case::assignment(in_body("c := E_Color#green;"))]
#[case::assignment_written_with_alias(in_body("c := E_Paint#green;"))]
#[case::comparison(in_body("b := c = E_Color#red;"))]
#[case::condition(in_body("IF c = E_Color#red THEN b := TRUE; END_IF;"))]
#[case::named_argument(in_body("b := F(c := E_Color#red);"))]
#[case::positional_argument(in_body("b := F(E_Color#red);"))]
fn apply_when_expression_value_of_written_enumeration_then_ok(#[case] program: String) {
    assert_eq!(codes_of(&program), codes(&[]));
}

#[rstest]
#[case::assignment(in_body("c := E_Color#blue;"))]
#[case::assignment_written_with_alias(in_body("c := E_Paint#blue;"))]
#[case::comparison(in_body("b := E_Color#blue = c;"))]
#[case::named_argument(in_body("b := F(c := E_Color#blue);"))]
fn apply_when_expression_value_not_a_member_then_enum_value_not_defined(#[case] program: String) {
    assert_eq!(codes_of(&program), codes(&[Problem::EnumValueNotDefined]));
}

#[rstest]
#[case::undeclared(in_body("c := E_Nope#red;"))]
#[case::elementary_alias(in_body("c := MYINT#red;"))]
#[case::comparison_undeclared(in_body("b := c = E_Nope#red;"))]
fn apply_when_expression_value_written_with_type_not_an_enumeration_then_enum_not_declared(
    #[case] program: String,
) {
    assert_eq!(codes_of(&program), codes(&[Problem::EnumNotDeclared]));
}
