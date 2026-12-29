//! A variable-length array (`ARRAY[*] OF INT`). The grammar accepts it in
//! every dialect and wherever an array specification is;
//! `rule_variable_length_array` in the analyzer gates and places it.

use super::common::*;
use spec_test_macro::spec_test;

/// The array the only parameter of the function `source` declares.
fn parameter_array(source: &str) -> ArraySubranges {
    let lib = parse_program(source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let function = cast!(&lib.elements[0], LibraryElementKind::FunctionDeclaration);
    let array = cast!(
        &function.variables[0].initializer,
        InitialValueAssignmentKind::Array
    );
    cast!(&array.spec, SpecificationKind::Inline).clone()
}

fn function(array: &str) -> String {
    format!("FUNCTION F : INT VAR_IN_OUT a : {array}; END_VAR F := 1; END_FUNCTION")
}

#[spec_test(REQ_VLA_parser_002)]
#[rstest]
#[case("ARRAY[*] OF INT", 1)]
#[case("ARRAY[*,*] OF INT", 2)]
#[case("ARRAY[*, *, *] OF INT", 3)]
fn parse_when_stars_then_variable_bound_for_each(#[case] array: &str, #[case] dimensions: usize) {
    let array = parameter_array(&function(array));

    let stars = cast!(&array.bounds, ArrayBounds::Variable);
    assert_eq!(stars.len(), dimensions);
    assert_eq!(array.type_name.named_type(), Some(TypeName::from("INT")));
}

#[test]
fn parse_when_star_then_span_is_the_star() {
    let source = function("ARRAY[*] OF INT");
    let array = parameter_array(&source);

    let stars = cast!(&array.bounds, ArrayBounds::Variable);
    assert_eq!(&source[stars[0].span.start..stars[0].span.end], "*");
}

#[spec_test(REQ_VLA_parser_003)]
#[rstest]
#[case("ARRAY[1..3, *] OF INT")]
#[case("ARRAY[*, 1..3] OF INT")]
#[case("ARRAY[*,] OF INT")]
#[case("ARRAY[**] OF INT")]
fn parse_when_star_mixed_or_malformed_then_syntax_error(#[case] array: &str) {
    let result = parse_program(
        &function(array),
        &FileId::default(),
        &CompilerOptions::default(),
    );

    assert_eq!(result.unwrap_err().code, "P0002");
}

#[spec_test(REQ_VLA_parser_001)]
fn from_dialect_when_edition_3_codesys_twincat_or_oip_then_allows_variable_length_arrays() {
    for dialect in Dialect::ALL {
        assert_eq!(
            CompilerOptions::from_dialect(*dialect).allow_variable_length_arrays,
            matches!(
                dialect,
                Dialect::Iec61131_3Ed3 | Dialect::Codesys | Dialect::TwinCat | Dialect::Oip
            ),
            "{dialect}"
        );
    }
}
