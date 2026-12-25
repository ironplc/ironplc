//! Tests for the argument of a `VAR_IN_OUT` of a function block call or a
//! method call: it refers to the caller's variable, so its type is exactly
//! the parameter's (P4059), whichever conversions a `VAR_INPUT` accepts.

use crate::test_helpers::{diagnostic_codes, rule_codes, rule_diagnostics};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;
use spec_test_macro::spec_test;

/// A program with an instance of a block for each `VAR_IN_OUT` type the
/// tests pass a variable to, whose body is `body`.
fn program(body: &str) -> String {
    format!(
        "TYPE
  MyInt : INT;
  Small : INT (0..100);
  Color : (RED, GREEN);
  Pair : STRUCT i : INT; d : DINT; END_STRUCT;
END_TYPE
FUNCTION_BLOCK OfInt
VAR_IN_OUT v : INT; END_VAR
METHOD Go
VAR_IN_OUT m : INT; END_VAR
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS OfInt
END_FUNCTION_BLOCK
FUNCTION_BLOCK OfDint
VAR_IN_OUT v : DINT; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK OfWord
VAR_IN_OUT v : WORD; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK OfReal
VAR_IN_OUT v : REAL; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK OfLreal
VAR_IN_OUT v : LREAL; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK OfString
VAR_IN_OUT v : STRING[20]; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR
  ofInt : OfInt; derived : Derived; ofDint : OfDint;
  ofWord : OfWord; ofReal : OfReal; ofLreal : OfLreal; ofString : OfString;
  i : INT; d : DINT; u : UINT; b8 : BYTE; w : WORD; r : REAL; l : LREAL;
  my : MyInt; small : Small; color : Color; p : Pair; ri : REF_TO INT;
  a : ARRAY[0..1] OF INT; s : STRING[20];
END_VAR
  {body}
END_PROGRAM"
    )
}

/// Every option that converts a stored value implicitly.
fn converting_options() -> CompilerOptions {
    CompilerOptions {
        allow_ref_to: true,
        allow_implicit_integer_conversion: true,
        ..CompilerOptions::from_dialect(Dialect::TwinCat)
    }
}

#[spec_test(REQ_IC_analyzer_144)]
#[rstest]
#[case::same_type("ofInt(v := i);")]
#[case::alias("ofInt(v := my);")]
#[case::subrange("ofInt(v := small);")]
#[case::element("ofInt(v := a[1]);")]
#[case::field("ofDint(v := p.d);")]
#[case::string("ofString(v := s);")]
#[case::inherited("derived(v := i);")]
#[case::method("ofInt.Go(m := i);")]
fn apply_when_in_out_argument_of_same_type_then_ok(#[case] body: &str) {
    let codes = rule_codes(super::apply, &program(body), &converting_options());
    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_IC_analyzer_144)]
#[rstest]
#[case::narrower("ofDint(v := i);")]
#[case::wider("ofInt(v := d);")]
#[case::other_sign("ofInt(v := u);")]
#[case::narrower_bit_string("ofWord(v := b8);")]
#[case::unsigned_of_same_width("ofWord(v := u);")]
#[case::real_for_lreal("ofLreal(v := r);")]
#[case::lreal_for_real("ofReal(v := l);")]
#[case::integer_for_real("ofReal(v := i);")]
#[case::subrange_of_other_base("ofDint(v := small);")]
#[case::enumeration("ofInt(v := color);")]
#[case::structure("ofInt(v := p);")]
#[case::array("ofInt(v := a);")]
#[case::reference("ofInt(v := ri);")]
#[case::integer_for_string("ofString(v := i);")]
#[case::element("ofDint(v := a[1]);")]
#[case::field("ofInt(v := p.d);")]
#[case::expression("ofInt(v := d + 1);")]
#[case::inherited("derived(v := d);")]
#[case::method("ofInt.Go(m := d);")]
fn apply_when_in_out_argument_of_other_type_then_p4059(#[case] body: &str) {
    assert_eq!(
        rule_codes(super::apply, &program(body), &converting_options()),
        [Problem::FunctionCallInOutArgTypeMismatch.code()]
    );
}

/// An untyped literal has no type to compare. A later stage reports that it
/// is not a variable.
#[test]
fn apply_when_in_out_argument_is_literal_of_other_kind_then_p4026() {
    assert_eq!(
        rule_codes(
            super::apply,
            &program("ofInt(v := 1.5);"),
            &converting_options()
        ),
        [Problem::FunctionCallArgTypeMismatch.code()]
    );
}

#[test]
fn apply_when_in_out_argument_of_other_type_then_names_both_types() {
    let diagnostics = rule_diagnostics(
        super::apply,
        &program("ofDint(v := i);"),
        &converting_options(),
    );
    assert_eq!(
        diagnostic_codes(&diagnostics),
        [Problem::FunctionCallInOutArgTypeMismatch.code()]
    );
    assert_eq!(
        diagnostics[0].described,
        [
            "function_block=ofDint",
            "parameter=v",
            "expected=dint",
            "actual=int"
        ]
    );
}
