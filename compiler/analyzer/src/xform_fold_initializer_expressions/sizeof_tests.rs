//! Tests of a `VAR CONSTANT` initializer that is, or uses, `SIZEOF` of a
//! type's name (`K : UDINT := SIZEOF(ST_Rec);`). The size is the one
//! `declared_size` computes; these test only that the fold uses it, and how
//! it reports a size it cannot use.
//!
//! The diagnostics tests run every rule, so that a cascade shows up.
use super::tests::find_var_decl;
use super::*;
use crate::stages::analyze;
use crate::test_helpers::{codes, parse_and_resolve_types_with_options, NOT_SUPPORTED_CODE};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_test::cast;
use rstest::rstest;

fn opts() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// A function block that declares `constants` in `VAR CONSTANT`, with the
/// structure `ST_Rec` of 8 bytes, `ST_Pad`, which needs padding, and
/// `Hidden`, which a variable of the block hides.
fn program(constants: &str) -> String {
    format!(
        "
TYPE ST_Rec : STRUCT a : DWORD; b : WORD; c : WORD; END_STRUCT; END_TYPE
TYPE ST_Pad : STRUCT a : DWORD; b : BYTE; END_STRUCT; END_TYPE
TYPE Hidden : STRUCT a : DWORD; END_STRUCT; END_TYPE
FUNCTION_BLOCK fb
VAR CONSTANT
    {constants}
END_VAR
VAR
    local : DINT;
    Hidden : LINT;
END_VAR
END_FUNCTION_BLOCK"
    )
}

/// The problem codes `analyze` reports for `source`, in order.
fn analyzed_codes(source: &str, options: &CompilerOptions) -> Vec<String> {
    let library = parse_program(source, &FileId::default(), options).unwrap();
    let (_, context) = analyze(&[&library], options).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect()
}

/// The magnitude of the integer literal `name` starts at after the fold.
fn integer_value(library: &Library, name: &str) -> u128 {
    let simple = cast!(
        &find_var_decl(library, name).initializer,
        InitialValueAssignmentKind::Simple
    );
    let lit = cast!(
        simple.initial_value.as_ref().unwrap(),
        ConstantKind::IntegerLiteral
    );
    lit.value.value.value
}

#[test]
fn apply_when_initializer_is_sizeof_structure_then_constant_is_its_size() {
    let source = program("K : UDINT := SIZEOF(ST_Rec);");
    let (library, context) = parse_and_resolve_types_with_options(&source, &opts());

    assert!(
        context.diagnostics().is_empty(),
        "{:?}",
        context.diagnostics()
    );
    assert_eq!(8, integer_value(&library, "K"));
}

#[test]
fn apply_when_initializer_is_sizeof_elementary_type_then_constant_is_its_size() {
    let source = program("K : UDINT := SIZEOF(LREAL);");
    let (library, context) = parse_and_resolve_types_with_options(&source, &opts());

    assert!(
        context.diagnostics().is_empty(),
        "{:?}",
        context.diagnostics()
    );
    assert_eq!(8, integer_value(&library, "K"));
}

#[test]
fn apply_when_initializer_uses_sizeof_and_other_constant_then_constant_folds() {
    let source = program("EXTRA : USINT := 4; K : UDINT := 10 * (SIZEOF(ST_Rec) + EXTRA);");
    let (library, context) = parse_and_resolve_types_with_options(&source, &opts());

    assert!(
        context.diagnostics().is_empty(),
        "{:?}",
        context.diagnostics()
    );
    assert_eq!(120, integer_value(&library, "K"));
}

#[test]
fn apply_when_initializer_is_sizeof_padded_structure_then_not_supported() {
    let source = program("K : UDINT := SIZEOF(ST_Pad);");

    assert_eq!(
        vec![
            NOT_SUPPORTED_CODE,
            Problem::ConstantMustHaveInitializer.code()
        ],
        analyzed_codes(&source, &opts())
    );
}

#[rstest]
#[case::variable("local")]
#[case::variable_that_hides_a_type("Hidden")]
fn apply_when_initializer_is_sizeof_variable_then_p4038(#[case] name: &str) {
    let source = program(&format!("K : UDINT := SIZEOF({name});"));

    assert_eq!(
        codes(&[
            Problem::InitializerNotConstantExpression,
            Problem::ConstantMustHaveInitializer
        ]),
        analyzed_codes(&source, &opts())
    );
}

#[test]
fn apply_when_initializer_is_sizeof_and_sizeof_disabled_then_p4038() {
    let options = CompilerOptions {
        allow_sizeof: false,
        ..opts()
    };
    let source = program("K : UDINT := SIZEOF(ST_Rec);");

    assert_eq!(
        codes(&[
            Problem::InitializerNotConstantExpression,
            Problem::ConstantMustHaveInitializer
        ]),
        analyzed_codes(&source, &options)
    );
}
