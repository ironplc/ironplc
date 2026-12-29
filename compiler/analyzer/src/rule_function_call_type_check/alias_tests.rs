//! Tests for a function's input and result of an alias type (`MyInt : INT`).
//! An alias is compatible with the type it names in every dialect
//! (ADR-0077), so a call is judged as an assignment to a variable of the
//! alias is.

use crate::test_helpers::{codes, diagnostic_codes, rule_codes, rule_diagnostics};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;
use spec_test_macro::spec_test;

use super::apply;

/// The types and variables the programs of these tests use.
const TYPES: &str = "
TYPE
    MyInt : INT;
    Twin : INT;
    Nested : MyInt;
    MyReal : LREAL;
    MyBool : BOOL;
    MyByte : BYTE;
    MyTime : TIME;
    Text : STRING[255];
    Wide : WSTRING[20];
    Small : INT (0..10);
    Color : (RED, GREEN);
    Paint : Color;
    Shade : Paint;
    Size : (LITTLE, LARGE);
END_TYPE";

const VARIABLES: &str = "
    i : INT; d : DINT; u : UINT; r : REAL; b : BOOL; t : TIME;
    s : STRING[255]; s10 : STRING[10]; w : WSTRING[20];
    m : MyInt; twin : Twin; nested : Nested;
    color : Color; paint : Paint; shade : Shade; size : Size;
    x : INT;";

/// Passes `argument` to a function's input of type `parameter`.
fn argument_program(parameter: &str, argument: &str) -> String {
    format!(
        "{TYPES}
FUNCTION F : INT VAR_INPUT N : {parameter}; END_VAR F := 1; END_FUNCTION
PROGRAM main VAR {VARIABLES} END_VAR x := F(N := {argument}); END_PROGRAM"
    )
}

/// Assigns the result of a function returning `returned` to a variable of
/// type `target`.
fn result_program(returned: &str, target: &str) -> String {
    format!(
        "{TYPES}
FUNCTION F : {returned} VAR_INPUT N : INT; END_VAR VAR v : {returned}; END_VAR F := v; END_FUNCTION
PROGRAM main VAR target : {target}; END_VAR target := F(N := 1); END_PROGRAM"
    )
}

#[spec_test(REQ_IC_analyzer_138)]
#[rstest]
#[case::literal("MyInt", "5")]
#[case::base_type("MyInt", "i")]
#[case::other_alias_of_base("MyInt", "twin")]
#[case::alias_of_alias("MyInt", "nested")]
#[case::to_alias_of_alias("Nested", "m")]
#[case::alias_to_base("INT", "m")]
#[case::widening("MyReal", "i")]
#[case::integer_literal_to_real("MyReal", "2")]
#[case::boolean_literal("MyBool", "TRUE")]
#[case::bit_string_literal("MyByte", "16#1")]
#[case::duration("MyTime", "t")]
#[case::string_literal("Text", "'abc'")]
#[case::string("Text", "s")]
#[case::string_of_other_length("Text", "s10")]
#[case::wide_string("Wide", "w")]
fn apply_when_argument_fits_type_alias_names_then_ok(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    let program = argument_program(parameter, argument);
    assert_eq!(
        rule_codes(apply, &program, &CompilerOptions::default()),
        codes(&[])
    );
}

/// The relation is the same in every dialect (ADR-0077).
#[rstest]
#[case::edition2(Dialect::Iec61131_3Ed2)]
#[case::edition3(Dialect::Iec61131_3Ed3)]
#[case::rusty(Dialect::Rusty)]
#[case::codesys(Dialect::Codesys)]
#[case::twincat(Dialect::TwinCat)]
fn apply_when_string_literal_to_alias_then_ok_in_every_dialect(#[case] dialect: Dialect) {
    let program = argument_program("Text", "'abc'");
    let options = CompilerOptions::from_dialect(dialect);
    assert_eq!(rule_codes(apply, &program, &options), codes(&[]));
}

#[spec_test(REQ_IC_analyzer_138)]
#[rstest]
#[case::narrowing("MyInt", "d")]
#[case::sign("MyInt", "u")]
#[case::real_to_integer("MyInt", "r")]
#[case::string_to_integer("MyInt", "'abc'")]
#[case::integer_to_string("Text", "i")]
#[case::other_encoding("Text", "w")]
fn apply_when_argument_does_not_fit_type_alias_names_then_error(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    let program = argument_program(parameter, argument);
    assert_eq!(
        rule_codes(apply, &program, &CompilerOptions::default()),
        codes(&[Problem::FunctionCallArgTypeMismatch])
    );
}

/// The diagnostic names the type as the declaration wrote it.
#[test]
fn apply_when_argument_does_not_fit_alias_then_expected_names_alias() {
    let program = argument_program("MyInt", "d");
    let diagnostics = rule_diagnostics(apply, &program, &CompilerOptions::default());
    assert_eq!(
        diagnostic_codes(&diagnostics),
        [Problem::FunctionCallArgTypeMismatch.code()]
    );
    assert!(
        diagnostics[0]
            .described
            .contains(&"expected=MyInt".to_owned()),
        "{:?}",
        diagnostics[0].described
    );
}

#[spec_test(REQ_IC_analyzer_139)]
#[rstest]
#[case::enumeration_to_alias("Paint", "color")]
#[case::alias_to_enumeration("Color", "paint")]
#[case::alias_of_alias("Color", "shade")]
fn apply_when_enumeration_argument_and_alias_then_ok(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    let program = argument_program(parameter, argument);
    assert_eq!(
        rule_codes(apply, &program, &CompilerOptions::default()),
        codes(&[])
    );
}

#[spec_test(REQ_IC_analyzer_139)]
#[rstest]
#[case::other_enumeration("Paint", "size")]
#[case::integer("Paint", "i")]
#[case::enumeration_to_integer_alias("MyInt", "color")]
fn apply_when_argument_is_not_the_enumeration_then_error(
    #[case] parameter: &str,
    #[case] argument: &str,
) {
    let program = argument_program(parameter, argument);
    assert_eq!(
        rule_codes(apply, &program, &CompilerOptions::default()),
        codes(&[Problem::FunctionCallArgTypeMismatch])
    );
}

#[spec_test(REQ_IC_analyzer_140)]
#[rstest]
#[case::base_to_alias("INT", "MyInt")]
#[case::alias_to_base("MyInt", "INT")]
#[case::other_alias_of_base("Twin", "MyInt")]
#[case::widening("INT", "MyReal")]
#[case::subrange("INT", "Small")]
#[case::string("STRING", "Text")]
#[case::enumeration("Color", "Paint")]
#[case::enumeration_alias("Paint", "Color")]
fn apply_when_result_fits_type_alias_names_then_ok(#[case] returned: &str, #[case] target: &str) {
    let program = result_program(returned, target);
    assert_eq!(
        rule_codes(apply, &program, &CompilerOptions::default()),
        codes(&[])
    );
}

#[spec_test(REQ_IC_analyzer_140)]
#[rstest]
#[case::narrowing("DINT", "MyInt")]
#[case::narrowing_to_subrange("DINT", "Small")]
#[case::string_to_integer("STRING", "MyInt")]
#[case::other_enumeration("Size", "Paint")]
fn apply_when_result_does_not_fit_type_alias_names_then_error(
    #[case] returned: &str,
    #[case] target: &str,
) {
    let program = result_program(returned, target);
    assert_eq!(
        rule_codes(apply, &program, &CompilerOptions::default()),
        codes(&[Problem::FunctionCallReturnTypeMismatch])
    );
}
