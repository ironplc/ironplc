//! The `BIT` data type (`--allow-bit-type`): a keyword naming an elementary
//! type under the flag, and an ordinary identifier without it.

use super::common::*;
use dsl::common::ElementaryTypeName;
use spec_test_macro::spec_test;

const STRUCTURE: &str = "TYPE S : STRUCT b : BIT; END_STRUCT; END_TYPE";

/// The type name of the only member of the only structure in `library`.
fn member_type(library: &Library) -> &InitialValueAssignmentKind {
    let decl = cast!(
        &library.elements[0],
        LibraryElementKind::DataTypeDeclaration
    );
    let structure = cast!(decl, DataTypeDeclarationKind::Structure);
    &structure.elements[0].init
}

#[spec_test(REQ_BIT_parser_002)]
fn parse_when_bit_type_off_then_bit_is_identifier() {
    let source = "TYPE bit : STRUCT a : INT; END_STRUCT; END_TYPE
FUNCTION_BLOCK fb VAR bit : INT; END_VAR bit := 1; END_FUNCTION_BLOCK";
    let library = parse_program(source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let decl = cast!(
        &library.elements[0],
        LibraryElementKind::DataTypeDeclaration
    );
    let structure = cast!(decl, DataTypeDeclarationKind::Structure);

    assert_eq!(structure.type_name, TypeName::from("bit"));

    let library =
        parse_program(STRUCTURE, &FileId::default(), &CompilerOptions::default()).unwrap();
    assert!(matches!(
        member_type(&library),
        InitialValueAssignmentKind::LateResolvedType(_)
    ));
}

#[spec_test(REQ_BIT_parser_003)]
fn parse_when_bit_type_on_then_bit_is_elementary_type() {
    let options = CompilerOptions {
        allow_bit_type: true,
        ..CompilerOptions::default()
    };
    let library = parse_program(STRUCTURE, &FileId::default(), &options).unwrap();

    let simple = cast!(member_type(&library), InitialValueAssignmentKind::Simple);
    assert_eq!(simple.type_name, ElementaryTypeName::BIT.into());
}
