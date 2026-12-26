//! Tests of an array bound that uses `SIZEOF` of a type's name
//! (`ARRAY[0..SIZEOF(ST_Rec) - 1] OF BYTE`). The size is the one
//! `declared_size` computes; these test only that the pass uses it, and how
//! it reports a `SIZEOF` it cannot use.

use super::*;
use crate::test_helpers::NOT_SUPPORTED_CODE;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::Dialect;
use ironplc_parser::parse_program;
use ironplc_test::cast;
use rstest::rstest;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// A function block with the structure `ST_Rec` of 8 bytes, `ST_Pad`,
/// which needs padding, a top-level constant `MAX_LEN` that sizes a string
/// member of `ST_Str`, a type `Hidden` that a variable of the block hides,
/// its own constant `PER` = 4 and variable `local`, and one array `a` with
/// the given upper bound.
fn library(upper: &str) -> Library {
    let source = format!(
        "
VAR_GLOBAL CONSTANT
    MAX_LEN : UDINT := 7;
END_VAR
TYPE ST_Rec : STRUCT a : DWORD; b : WORD; c : WORD; END_STRUCT; END_TYPE
TYPE ST_Pad : STRUCT a : DWORD; b : BYTE; END_STRUCT; END_TYPE
TYPE ST_Str : STRUCT s : STRING(MAX_LEN); END_STRUCT; END_TYPE
TYPE Hidden : STRUCT a : DWORD; END_STRUCT; END_TYPE
FUNCTION_BLOCK fb
VAR CONSTANT
    PER : USINT := 4;
END_VAR
VAR
    local : DINT;
    Hidden : LINT;
    a : ARRAY[0..{upper}] OF BYTE;
END_VAR
END_FUNCTION_BLOCK"
    );
    let options = CompilerOptions {
        allow_top_level_var_global: true,
        ..twincat()
    };
    parse_program(&source, &FileId::default(), &options).unwrap()
}

/// The upper bound of the array `a` after the pass, as its sign and
/// magnitude.
fn upper_bound(lib: &Library) -> (bool, u128) {
    let fb = cast!(
        &lib.elements[5],
        LibraryElementKind::FunctionBlockDeclaration
    );
    let a = fb
        .variables
        .iter()
        .find(|v| v.identifier.to_string() == "a")
        .unwrap();
    let array = cast!(&a.initializer, InitialValueAssignmentKind::Array);
    let subranges = cast!(&array.spec, SpecificationKind::Inline);
    let ranges = cast!(&subranges.bounds, ArrayBounds::Fixed);
    let end = cast!(&ranges[0].end, SignedIntegerRef::Literal);
    (end.is_neg, end.value.value)
}

#[rstest]
#[case::sizeof_alone("SIZEOF(ST_Rec)", 8)]
#[case::sizeof_minus_one("SIZEOF(ST_Rec) - 1", 7)]
#[case::sizeof_with_own_constant("(10 * (SIZEOF(ST_Rec) + PER)) - 1", 119)]
#[case::sizeof_lower_case("sizeof(ST_Rec)", 8)]
#[case::sizeof_elementary_type("SIZEOF(LREAL) + SIZEOF(INT)", 10)]
#[case::sizeof_with_constant_string_length("SIZEOF(ST_Str)", 8)]
fn apply_when_bound_uses_sizeof_of_type_then_resolves_to_value(
    #[case] upper: &str,
    #[case] expected: u128,
) {
    let (lib, diagnostics) = apply(library(upper), &twincat()).unwrap();

    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!((false, expected), upper_bound(&lib));
}

#[rstest]
#[case::variable("SIZEOF(local)")]
#[case::variable_that_hides_a_type("SIZEOF(Hidden)")]
#[case::undeclared_name("SIZEOF(ST_Missing)")]
#[case::expression_operand("SIZEOF(PER + 1)")]
fn apply_when_bound_uses_sizeof_of_non_type_then_p4117(#[case] upper: &str) {
    let (_, diagnostics) = apply(library(upper), &twincat()).unwrap();

    let codes: Vec<_> = diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, vec![Problem::ArrayBoundNotConstantExpression.code()]);
}

#[test]
fn apply_when_bound_uses_sizeof_of_padded_structure_then_not_supported() {
    let (_, diagnostics) = apply(library("SIZEOF(ST_Pad)"), &twincat()).unwrap();

    let codes: Vec<_> = diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, vec![NOT_SUPPORTED_CODE]);
}

#[rstest]
#[case::declared_type("SIZEOF(ST_Rec)")]
#[case::elementary_type("SIZEOF(LREAL)")]
fn apply_when_bound_uses_sizeof_and_sizeof_disabled_then_p4117(#[case] upper: &str) {
    let options = CompilerOptions {
        allow_sizeof: false,
        ..twincat()
    };
    let (_, diagnostics) = apply(library(upper), &options).unwrap();

    let codes: Vec<_> = diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, vec![Problem::ArrayBoundNotConstantExpression.code()]);
}
