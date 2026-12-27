//! An incomplete address on an element of a structure
//! (`STRUCT start AT %I* : BOOL; END_STRUCT`). The grammar recognizes it in
//! every dialect; the analyzer enforces `--allow-structure-member-address`.

use super::common::*;
use dsl::common::AddressAssignment;

fn first_element_address(source: &'static str) -> Option<AddressAssignment> {
    let library = parse_text(source);
    let declaration = cast!(
        &library.elements[0],
        LibraryElementKind::DataTypeDeclaration
    );
    let structure = cast!(declaration, DataTypeDeclarationKind::Structure);
    structure.elements[0].address.clone()
}

#[test]
fn parse_when_structure_element_has_incomplete_address_then_recorded() {
    let address =
        first_element_address("TYPE S : STRUCT a AT %Q* : BOOL; END_STRUCT; END_TYPE").unwrap();
    assert_eq!(LocationPrefix::Q, address.location);
}

#[test]
fn parse_when_structure_element_has_no_address_then_none() {
    assert!(first_element_address("TYPE S : STRUCT a : BOOL; END_STRUCT; END_TYPE").is_none());
}

/// A complete address is not part of the extension.
#[test]
fn parse_when_structure_element_has_complete_address_then_error() {
    let source = "TYPE S : STRUCT a AT %IX0.0 : BOOL; END_STRUCT; END_TYPE";
    assert!(parse_program(source, &FileId::default(), &CompilerOptions::default()).is_err());
}

/// No toolchain is known to take an address on an element of a union.
#[test]
fn parse_when_union_element_has_address_then_error() {
    let options = CompilerOptions {
        allow_union: true,
        ..CompilerOptions::default()
    };
    let source = "TYPE U : UNION a AT %I* : BOOL; b : BYTE; END_UNION; END_TYPE";
    assert!(parse_program(source, &FileId::default(), &options).is_err());
}
