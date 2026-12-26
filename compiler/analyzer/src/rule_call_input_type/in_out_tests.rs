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

/// A program that passes a variable of type `argument` for a `VAR_IN_OUT`
/// of type `parameter`, declared in a section that opens with `section`, in
/// a call of a function block and in a call of a method.
fn passing(section: &str, parameter: &str, argument: &str) -> String {
    format!(
        "TYPE
  MyInt : INT;
  Color : (RED, GREEN);
  Paint : Color;
  Shade : (DARK, LIGHT);
  Pair : STRUCT i : INT; d : DINT; END_STRUCT;
  PairToo : Pair;
  Twin : STRUCT i : INT; d : DINT; END_STRUCT;
  Row : ARRAY[0..1] OF INT;
  Line : ARRAY[0..1] OF INT;
  Name : STRING[20];
  RefInt : REF_TO INT;
  RefDint : REF_TO DINT;
  Referring : REFERENCE TO INT;
END_TYPE
FUNCTION_BLOCK Base
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Base
END_FUNCTION_BLOCK
FUNCTION_BLOCK Other
END_FUNCTION_BLOCK
FUNCTION_BLOCK Callee
{section} v : {parameter}; END_VAR
METHOD Go
{section} m : {parameter}; END_VAR
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR f : Callee; x : {argument}; END_VAR
  f(v := x);
  f.Go(m := x);
END_PROGRAM"
    )
}

/// The problems of both calls of [`passing`], where a string declared
/// without a length holds 80 characters.
fn passing_codes(section: &str, parameter: &str, argument: &str) -> Vec<String> {
    rule_codes(
        super::apply,
        &passing(section, parameter, argument),
        &CompilerOptions {
            policy_default_string_length: 80,
            ..converting_options()
        },
    )
}

/// What both calls report when the argument's type is not accepted.
fn mismatch_in_both_calls() -> [&'static str; 2] {
    [Problem::FunctionCallInOutArgTypeMismatch.code(); 2]
}

#[spec_test(REQ_IC_analyzer_150)]
#[rstest]
#[case::equal("STRING[20]", "STRING[20]")]
#[case::longer("STRING[20]", "STRING[21]")]
#[case::alias("STRING[20]", "Name")]
#[case::alias_parameter("Name", "STRING[20]")]
#[case::undeclared_length("STRING", "STRING")]
#[case::length_that_is_the_default("STRING", "STRING[80]")]
#[case::default_that_is_the_length("STRING[80]", "STRING")]
#[case::wide("WSTRING[20]", "WSTRING[30]")]
fn apply_when_in_out_string_holds_parameters_length_then_ok(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    let codes = passing_codes("VAR_IN_OUT", parameter, argument);
    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_IC_analyzer_150)]
#[rstest]
#[case::shorter("STRING[20]", "STRING[19]")]
#[case::alias("STRING[21]", "Name")]
#[case::alias_parameter("Name", "STRING[4]")]
#[case::shorter_than_the_default("STRING", "STRING[79]")]
#[case::default_shorter_than_the_length("STRING[81]", "STRING")]
#[case::wide("WSTRING[20]", "WSTRING[19]")]
#[case::other_width("STRING[20]", "WSTRING[20]")]
fn apply_when_in_out_string_too_short_or_of_other_width_then_p4059(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    assert_eq!(
        passing_codes("VAR_IN_OUT", parameter, argument),
        mismatch_in_both_calls()
    );
}

/// `STRING` holds 254 characters in the IEC profiles, so the `STRING[80]`
/// that the vendor profiles accept for it is too short.
#[spec_test(REQ_IC_analyzer_150)]
#[test]
fn apply_when_in_out_string_shorter_than_default_of_profile_then_names_both_lengths() {
    let options = CompilerOptions {
        policy_default_string_length: 254,
        ..converting_options()
    };
    let diagnostics = rule_diagnostics(
        super::apply,
        &passing("VAR_IN_OUT", "STRING", "STRING[80]"),
        &options,
    );
    assert_eq!(diagnostic_codes(&diagnostics), mismatch_in_both_calls());
    assert_eq!(
        diagnostics[0].described,
        [
            "function_block=f",
            "parameter=v",
            "expected=STRING[254]",
            "actual=STRING[80]"
        ]
    );
}

/// The callee does not write a `VAR_IN_OUT CONSTANT`.
#[spec_test(REQ_IC_analyzer_150)]
#[test]
fn apply_when_in_out_constant_string_too_short_then_ok() {
    let codes = passing_codes("VAR_IN_OUT CONSTANT", "STRING[20]", "STRING[4]");
    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_IC_analyzer_150)]
#[test]
fn apply_when_in_out_constant_string_of_other_width_then_p4059() {
    assert_eq!(
        passing_codes("VAR_IN_OUT CONSTANT", "STRING[20]", "WSTRING[20]"),
        mismatch_in_both_calls()
    );
}

#[spec_test(REQ_IC_analyzer_151)]
#[rstest]
#[case::spelled_in_place("ARRAY[0..1] OF INT", "ARRAY[0..1] OF INT")]
#[case::named("Row", "Row")]
#[case::named_and_in_place("Row", "ARRAY[0..1] OF INT")]
#[case::two_names("Row", "Line")]
#[case::alias_element("ARRAY[0..1] OF INT", "ARRAY[0..1] OF MyInt")]
#[case::structure_element("ARRAY[0..1] OF Pair", "ARRAY[0..1] OF PairToo")]
#[case::string_element("ARRAY[0..1] OF STRING[20]", "ARRAY[0..1] OF STRING[20]")]
#[case::string_element_of_default_length("ARRAY[0..1] OF STRING", "ARRAY[0..1] OF STRING[80]")]
#[case::two_dimensions("ARRAY[0..1, 1..3] OF INT", "ARRAY[0..1, 1..3] OF INT")]
#[case::array_element("ARRAY[0..2] OF Row", "ARRAY[0..2] OF Line")]
fn apply_when_in_out_array_of_same_bounds_and_elements_then_ok(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    let codes = passing_codes("VAR_IN_OUT", parameter, argument);
    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_IC_analyzer_151)]
#[rstest]
#[case::integer("ARRAY[0..1] OF INT", "INT")]
#[case::integer_for_named("Row", "INT")]
#[case::fewer_elements("ARRAY[0..2] OF INT", "ARRAY[0..1] OF INT")]
#[case::more_elements("ARRAY[0..1] OF INT", "ARRAY[0..2] OF INT")]
#[case::as_many_elements_from_another_bound("ARRAY[0..1] OF INT", "ARRAY[1..2] OF INT")]
#[case::other_dimensions("ARRAY[0..5] OF INT", "ARRAY[0..1, 0..2] OF INT")]
#[case::other_element("ARRAY[0..1] OF INT", "ARRAY[0..1] OF DINT")]
#[case::other_structure_element("ARRAY[0..1] OF Pair", "ARRAY[0..1] OF Twin")]
#[case::other_enumeration_element("ARRAY[0..1] OF Color", "ARRAY[0..1] OF Shade")]
#[case::shorter_string_element("ARRAY[0..1] OF STRING[20]", "ARRAY[0..1] OF STRING[4]")]
#[case::longer_string_element("ARRAY[0..1] OF STRING[20]", "ARRAY[0..1] OF STRING[21]")]
fn apply_when_in_out_array_of_other_bounds_or_elements_then_p4059(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    assert_eq!(
        passing_codes("VAR_IN_OUT", parameter, argument),
        mismatch_in_both_calls()
    );
}

#[spec_test(REQ_IC_analyzer_152)]
#[rstest]
#[case::structure("Pair", "Pair")]
#[case::structure_alias("Pair", "PairToo")]
#[case::structure_alias_parameter("PairToo", "Pair")]
#[case::enumeration("Color", "Color")]
#[case::enumeration_alias("Color", "Paint")]
#[case::enumeration_in_place("(ON, OFF)", "(ON, OFF)")]
#[case::function_block("Base", "Base")]
#[case::derived_function_block("Base", "Derived")]
#[case::reference("RefInt", "RefInt")]
#[case::reference_in_place("RefInt", "REF_TO INT")]
#[case::reference_to_alias("RefInt", "REF_TO MyInt")]
fn apply_when_in_out_argument_of_same_named_type_then_ok(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    let codes = passing_codes("VAR_IN_OUT", parameter, argument);
    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_IC_analyzer_152)]
#[rstest]
#[case::integer_for_structure("Pair", "INT")]
#[case::structure_of_same_fields("Pair", "Twin")]
#[case::integer_for_enumeration("Color", "INT")]
#[case::integer_of_enumerations_size("Color", "DINT")]
#[case::other_enumeration("Color", "Shade")]
#[case::enumeration_in_place_of_other_members("(ON, OFF)", "(OPEN, SHUT)")]
#[case::integer_for_function_block("Base", "INT")]
#[case::other_function_block("Base", "Other")]
#[case::base_for_derived("Derived", "Base")]
#[case::reference_to_other_type("RefInt", "RefDint")]
#[case::reference_in_place_to_other_type("RefInt", "REF_TO DINT")]
fn apply_when_in_out_argument_of_other_named_type_then_p4059(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    assert_eq!(
        passing_codes("VAR_IN_OUT", parameter, argument),
        mismatch_in_both_calls()
    );
}

/// `x : REFERENCE TO INT` reads as the `INT` it refers to, so an `INT` given
/// for a reference is not told from the reference.
#[test]
fn apply_when_in_out_reference_given_reference_to_variable_then_ok() {
    let codes = passing_codes("VAR_IN_OUT", "Referring", "REFERENCE TO INT");
    assert!(codes.is_empty(), "{codes:?}");
}
