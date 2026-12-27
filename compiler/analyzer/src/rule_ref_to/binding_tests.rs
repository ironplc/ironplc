//! Tests for what a reference may be bound to: a variable that is held as
//! the type the reference refers to is, in every dialect and with type
//! punning allowed too, however the reference reaches the place that holds
//! it.

use crate::test_helpers::rule_codes;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use rstest::rstest;
use spec_test_macro::spec_test;

/// The CODESYS dialect, which allows type punning.
fn punning() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::Codesys)
}

/// The TwinCAT dialect, which does not allow type punning.
fn no_punning() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// A program that binds a pointer to `viewed` to a variable of the type
/// `variable`.
fn bound(viewed: &str, variable: &str) -> String {
    format!(
        "TYPE
  Colour : (RED, GREEN);
  Level : INT(0..10);
  Pair : STRUCT a : INT; b : INT; END_STRUCT;
  Twin : STRUCT a : INT; b : INT; END_STRUCT;
  Wide : STRUCT a : INT; b : DINT; END_STRUCT;
END_TYPE
FUNCTION_BLOCK Base
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Base
END_FUNCTION_BLOCK
PROGRAM Main
VAR
  v : {variable};
  p : POINTER TO {viewed};
END_VAR
  p := ADR(v);
END_PROGRAM"
    )
}

fn mismatch() -> Vec<String> {
    vec![Problem::ReferenceTypeMismatch.code().to_string()]
}

#[spec_test(REQ_IC_analyzer_153)]
#[rstest]
#[case::same_type("INT", "INT")]
#[case::real_as_dword("DWORD", "REAL")]
#[case::dword_as_real("REAL", "DWORD")]
#[case::udint_as_dint("DINT", "UDINT")]
#[case::time_as_dword("DWORD", "TIME")]
#[case::date_as_udint("UDINT", "DATE")]
#[case::time_of_day_as_dint("DINT", "TOD")]
#[case::date_and_time_as_dword("DWORD", "DT")]
#[case::lreal_as_lword("LWORD", "LREAL")]
#[case::ulint_as_lint("LINT", "ULINT")]
#[case::uint_as_word("WORD", "UINT")]
#[case::word_as_uint("UINT", "WORD")]
#[case::usint_as_byte("BYTE", "USINT")]
#[case::enumeration_as_dint("DINT", "Colour")]
#[case::dword_as_enumeration("Colour", "DWORD")]
#[case::subrange_as_its_base("INT", "Level")]
#[case::int_as_subrange("Level", "INT")]
fn apply_when_bound_to_type_held_the_same_way_and_type_punning_allowed_then_ok(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    let codes = rule_codes(super::apply, &bound(viewed, variable), &punning());
    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_IC_analyzer_153)]
#[rstest]
#[case::string_as_byte("BYTE", "STRING[10]")]
#[case::dint_as_int("INT", "DINT")]
#[case::int_as_dint("DINT", "INT")]
#[case::dword_as_byte("BYTE", "DWORD")]
#[case::lword_as_dword("DWORD", "LWORD")]
#[case::lreal_as_real("REAL", "LREAL")]
#[case::int_as_word("WORD", "INT")]
#[case::word_as_int("INT", "WORD")]
#[case::uint_as_int("INT", "UINT")]
#[case::sint_as_byte("BYTE", "SINT")]
#[case::bool_as_byte("BYTE", "BOOL")]
#[case::byte_as_bool("BOOL", "BYTE")]
#[case::int_as_string("STRING", "INT")]
#[case::enumeration_as_int("INT", "Colour")]
#[case::subrange_as_word("WORD", "Level")]
fn apply_when_bound_to_type_held_differently_and_type_punning_allowed_then_p2032(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    assert_eq!(
        rule_codes(super::apply, &bound(viewed, variable), &punning()),
        mismatch()
    );
}

#[spec_test(REQ_IC_analyzer_153)]
#[rstest]
#[case::real_as_dword("DWORD", "REAL")]
#[case::uint_as_word("WORD", "UINT")]
#[case::string_as_byte("BYTE", "STRING[10]")]
#[case::subrange_as_its_base("INT", "Level")]
fn apply_when_bound_to_another_type_and_type_punning_not_allowed_then_p2032(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    assert_eq!(
        rule_codes(super::apply, &bound(viewed, variable), &no_punning()),
        mismatch()
    );
}

#[spec_test(REQ_IC_analyzer_154)]
#[rstest]
#[case::same_bounds("ARRAY[0..1] OF DINT", "ARRAY[0..1] OF DINT")]
#[case::other_bounds("ARRAY[0..1] OF DINT", "ARRAY[1..2] OF DINT")]
#[case::more_elements("ARRAY[0..1] OF DINT", "ARRAY[0..3] OF DINT")]
#[case::other_dimensions("ARRAY[0..1, 0..1] OF INT", "ARRAY[1..4] OF INT")]
#[case::strings_of_one_length("ARRAY[0..1] OF STRING[10]", "ARRAY[1..2] OF STRING[10]")]
#[case::elements_held_the_same_way("ARRAY[0..1] OF DWORD", "ARRAY[0..1] OF REAL")]
#[case::structures("ARRAY[0..1] OF Pair", "ARRAY[1..3] OF Pair")]
#[case::structures_of_the_same_fields("ARRAY[0..1] OF Twin", "ARRAY[0..1] OF Pair")]
#[case::references("ARRAY[0..1] OF POINTER TO INT", "ARRAY[1..2] OF POINTER TO INT")]
fn apply_when_bound_to_array_spelled_in_place_with_room_then_ok(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    for options in [punning(), no_punning()] {
        let codes = rule_codes(super::apply, &bound(viewed, variable), &options);
        assert!(codes.is_empty(), "{codes:?}");
    }
}

#[spec_test(REQ_IC_analyzer_154)]
#[rstest]
#[case::fewer_elements("ARRAY[0..3] OF DINT", "ARRAY[0..1] OF DINT")]
#[case::fewer_elements_in_all("ARRAY[0..1, 0..2] OF INT", "ARRAY[1..4] OF INT")]
#[case::elements_held_differently("ARRAY[0..1] OF WORD", "ARRAY[0..1] OF INT")]
#[case::strings_of_another_length("ARRAY[0..1] OF STRING[20]", "ARRAY[0..1] OF STRING[10]")]
#[case::other_structures("ARRAY[0..1] OF Wide", "ARRAY[0..1] OF Pair")]
#[case::references_to_another_type(
    "ARRAY[0..1] OF POINTER TO DINT",
    "ARRAY[0..1] OF POINTER TO INT"
)]
#[case::not_an_array("ARRAY[0..1] OF INT", "INT")]
#[case::an_array_as_its_element("INT", "ARRAY[0..1] OF INT")]
fn apply_when_bound_to_array_spelled_in_place_held_differently_then_p2032(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    for options in [punning(), no_punning()] {
        assert_eq!(
            rule_codes(super::apply, &bound(viewed, variable), &options),
            mismatch()
        );
    }
}

/// A type spelled in place has no name to be another type by, so it is
/// judged by how it is held alone, without type punning too.
#[spec_test(REQ_IC_analyzer_154)]
#[rstest]
#[case::subrange_as_its_base("INT", "INT(0..10)")]
#[case::subrange_as_word("WORD", "UINT(0..10)")]
fn apply_when_bound_to_subrange_spelled_in_place_held_the_same_way_then_ok(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    for options in [punning(), no_punning()] {
        let codes = rule_codes(super::apply, &bound(viewed, variable), &options);
        assert!(codes.is_empty(), "{codes:?}");
    }
}

#[spec_test(REQ_IC_analyzer_154)]
#[test]
fn apply_when_bound_to_subrange_spelled_in_place_held_differently_then_p2032() {
    for options in [punning(), no_punning()] {
        assert_eq!(
            rule_codes(super::apply, &bound("WORD", "INT(0..10)"), &options),
            mismatch()
        );
    }
}

#[spec_test(REQ_IC_analyzer_155)]
#[rstest]
#[case::shorter("STRING", "STRING[10]")]
#[case::wide("WSTRING", "WSTRING[10]")]
fn apply_when_bound_to_string_of_another_length_and_type_punning_allowed_then_ok(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    let codes = rule_codes(super::apply, &bound(viewed, variable), &punning());
    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_IC_analyzer_155)]
#[rstest]
#[case::narrow_as_wide("WSTRING", "STRING")]
#[case::wide_as_narrow("STRING", "WSTRING[10]")]
fn apply_when_bound_to_string_of_another_encoding_and_type_punning_allowed_then_p2032(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    assert_eq!(
        rule_codes(super::apply, &bound(viewed, variable), &punning()),
        mismatch()
    );
}

#[spec_test(REQ_IC_analyzer_156)]
#[rstest]
#[case::structure("Pair", "Pair")]
#[case::structure_of_the_same_fields("Twin", "Pair")]
#[case::function_block("Base", "Base")]
#[case::reference("POINTER TO INT", "POINTER TO INT")]
fn apply_when_bound_to_type_of_the_same_shape_and_type_punning_allowed_then_ok(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    let codes = rule_codes(super::apply, &bound(viewed, variable), &punning());
    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_IC_analyzer_156)]
#[rstest]
#[case::structure_of_other_fields("Wide", "Pair")]
#[case::structure_as_dint("DINT", "Pair")]
#[case::derived_block_as_its_base("Base", "Derived")]
#[case::reference_as_dword("DWORD", "POINTER TO INT")]
#[case::dword_as_reference("POINTER TO INT", "DWORD")]
#[case::reference_to_another_type("POINTER TO DWORD", "POINTER TO REAL")]
fn apply_when_bound_to_type_of_another_shape_and_type_punning_allowed_then_p2032(
    #[case] viewed: &str,
    #[case] variable: &str,
) {
    assert_eq!(
        rule_codes(super::apply, &bound(viewed, variable), &punning()),
        mismatch()
    );
}

/// A function and a block that each leave a pointer to `pointed`: the
/// function as its result and in an output, the block in an output and as
/// the result of a method, whose type is spelled in place. The program
/// stores each in a pointer to `INT` with `body`.
fn left_by_call(pointed: &str, body: &str) -> String {
    format!(
        "FUNCTION F : POINTER TO {pointed}
VAR_IN_OUT d : {pointed}; END_VAR
VAR_OUTPUT q : POINTER TO {pointed}; END_VAR
  F := ADR(d);
  q := ADR(d);
END_FUNCTION
FUNCTION_BLOCK Block
VAR d : {pointed}; END_VAR
VAR_OUTPUT q : POINTER TO {pointed}; END_VAR
METHOD M : POINTER TO {pointed}
  M := ADR(d);
END_METHOD
  q := ADR(d);
END_FUNCTION_BLOCK
PROGRAM Main
VAR
  x : {pointed};
  k : Block;
  p : POINTER TO INT;
  other : POINTER TO {pointed};
END_VAR
  {body}
END_PROGRAM"
    )
}

#[spec_test(REQ_IC_analyzer_157)]
#[rstest]
#[case::function_result("p := F(x);")]
#[case::function_result_in_parentheses("p := (F(x));")]
#[case::method_result("p := k.M();")]
#[case::function_output("other := F(x, q => p);")]
#[case::block_output("k(q => p);")]
fn apply_when_reference_left_by_call_stored_where_it_does_not_fit_then_p2032(#[case] body: &str) {
    for options in [punning(), no_punning()] {
        assert_eq!(
            rule_codes(super::apply, &left_by_call("DINT", body), &options),
            mismatch()
        );
    }
}

#[spec_test(REQ_IC_analyzer_157)]
#[rstest]
#[case::function_result("p := F(x);")]
#[case::method_result("p := k.M();")]
#[case::function_output("other := F(x, q => p);")]
#[case::block_output("k(q => p);")]
fn apply_when_reference_left_by_call_stored_where_it_fits_then_ok(#[case] body: &str) {
    for options in [punning(), no_punning()] {
        let codes = rule_codes(super::apply, &left_by_call("INT", body), &options);
        assert!(codes.is_empty(), "{codes:?}");
    }
}

/// With type punning a result fits where a reference assigned from a
/// variable does: a pointer to a `UINT` in a pointer to a `WORD`.
#[spec_test(REQ_IC_analyzer_157)]
#[test]
fn apply_when_reference_left_by_call_is_to_type_held_the_same_way_then_ok_only_with_type_punning() {
    let program =
        left_by_call("UINT", "p := F(x);").replace("p : POINTER TO INT", "p : POINTER TO WORD");

    let codes = rule_codes(super::apply, &program, &punning());
    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(
        rule_codes(super::apply, &program, &no_punning()),
        mismatch()
    );
}
