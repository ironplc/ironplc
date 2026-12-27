//! An integer written with its type as the default of a subrange
//! (`INT(1..5) := INT#3`). The grammar recognizes it in every dialect; the
//! analyzer enforces `--allow-typed-subrange-default`.

use super::common::*;
use dsl::common::{IntegerLiteral, IntegerTypeName, SubrangeInitialValueAssignment};

fn typed_default(library: &Library) -> IntegerLiteral {
    let declaration = cast!(
        &library.elements[0],
        LibraryElementKind::DataTypeDeclaration
    );
    let subrange = cast!(declaration, DataTypeDeclarationKind::Subrange);
    subrange.default.clone().unwrap()
}

#[test]
fn parse_when_subrange_type_default_has_type_then_kept() {
    let default = typed_default(&parse_text("TYPE L : INT(1..5) := INT#3; END_TYPE"));
    assert_eq!(Some(IntegerTypeName::INT), default.data_type);
    assert_eq!("3", default.value.to_string());
}

#[test]
fn parse_when_subrange_variable_default_has_type_then_kept() {
    let library = parse_text("PROGRAM main VAR m : INT(1..5) := INT#3; END_VAR END_PROGRAM");
    let program = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let SubrangeInitialValueAssignment { initial_value, .. } = cast!(
        &program.variables[0].initializer,
        InitialValueAssignmentKind::Subrange
    );
    assert_eq!("INT#3", initial_value.as_ref().unwrap().to_string());
}

/// Only an integer type is the type of a subrange's default, and a radix
/// needs one.
#[rstest]
#[case::bit_string("WORD#3")]
#[case::untyped_radix("16#3")]
fn parse_when_subrange_default_is_not_typed_integer_then_error(#[case] default: &str) {
    let source = format!("TYPE L : INT(1..5) := {default}; END_TYPE");
    assert!(parse_program(&source, &FileId::default(), &CompilerOptions::default()).is_err());
}
