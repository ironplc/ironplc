//! An array whose element type is a subrange spelled in place
//! (`ARRAY[1..3] OF UINT(1..10)`). The grammar accepts it in every dialect;
//! `rule_array_subrange_element_allowed` in the analyzer gates it.

use super::common::*;
use dsl::common::{ArraySubranges, ElementaryTypeName, SignedIntegerRef};

/// The array subranges of the inline array a declaration names.
fn inline_array(init: &InitialValueAssignmentKind) -> &ArraySubranges {
    let array = cast!(init, InitialValueAssignmentKind::Array);
    cast!(&array.spec, SpecificationKind::Inline)
}

/// The base type and the bounds of a subrange element type, each bound as
/// the source spells it: a literal's value, or a constant's name.
fn subrange_element(subranges: &ArraySubranges) -> (ElementaryTypeName, String, String) {
    let spec = cast!(&subranges.type_name, ArrayElementType::Subrange);
    let bound = |bound: &SignedIntegerRef| match bound {
        SignedIntegerRef::Literal(value) => value.to_string(),
        SignedIntegerRef::Constant(name) => name.to_string(),
        SignedIntegerRef::Expression(_) | SignedIntegerRef::Typed(_) => {
            panic!("an element type's bound is a literal or a name")
        }
    };
    (
        spec.type_name.clone(),
        bound(&spec.subrange.start),
        bound(&spec.subrange.end),
    )
}

#[test]
fn parse_when_array_of_inline_subrange_then_subrange_element() {
    let lib = parse_text(
        "PROGRAM main
VAR
    a : ARRAY[1..3] OF UINT(1..10);
END_VAR
END_PROGRAM",
    );
    let prog = cast!(&lib.elements[0], LibraryElementKind::ProgramDeclaration);
    let subranges = inline_array(&prog.variables[0].initializer);

    assert_eq!(fixed_bounds(subranges).len(), 1);
    assert!(subranges.ref_to.is_none());
    assert_eq!(
        subrange_element(subranges),
        (ElementaryTypeName::UINT, "1".into(), "10".into())
    );
    assert_eq!(subranges.type_name.named_type(), None);
}

#[test]
fn parse_when_array_of_inline_subrange_with_constant_bound_then_bound_is_constant() {
    let lib = parse_text(
        "PROGRAM main
VAR
    a : ARRAY[1..3] OF DINT(-5..MaxValue);
END_VAR
END_PROGRAM",
    );
    let prog = cast!(&lib.elements[0], LibraryElementKind::ProgramDeclaration);

    assert_eq!(
        subrange_element(inline_array(&prog.variables[0].initializer)),
        (ElementaryTypeName::DINT, "-5".into(), "MaxValue".into())
    );
}

#[test]
fn parse_when_array_of_inline_subrange_with_initializer_then_initializer_kept() {
    let lib = parse_text(
        "PROGRAM main
VAR
    a : ARRAY[1..3] OF UINT(1..10) := [3(4)];
END_VAR
END_PROGRAM",
    );
    let prog = cast!(&lib.elements[0], LibraryElementKind::ProgramDeclaration);
    let array = cast!(
        &prog.variables[0].initializer,
        InitialValueAssignmentKind::Array
    );

    assert_eq!(array.initial_values.len(), 1);
    assert_eq!(
        subrange_element(inline_array(&prog.variables[0].initializer)),
        (ElementaryTypeName::UINT, "1".into(), "10".into())
    );
}

#[test]
fn parse_when_array_type_of_inline_subrange_then_subrange_element() {
    let lib = parse_text("TYPE A : ARRAY[0..1, 0..2] OF INT(0..100); END_TYPE");
    let dt = cast!(&lib.elements[0], LibraryElementKind::DataTypeDeclaration);
    let array = cast!(dt, DataTypeDeclarationKind::Array);
    let subranges = cast!(&array.spec, SpecificationKind::Inline);

    assert_eq!(fixed_bounds(subranges).len(), 2);
    assert_eq!(
        subrange_element(subranges),
        (ElementaryTypeName::INT, "0".into(), "100".into())
    );
}

#[test]
fn parse_when_struct_field_array_of_inline_subrange_then_subrange_element() {
    let lib = parse_text(
        "TYPE S : STRUCT
    f : ARRAY[1..2] OF USINT(1..9);
END_STRUCT;
END_TYPE",
    );
    let dt = cast!(&lib.elements[0], LibraryElementKind::DataTypeDeclaration);
    let structure = cast!(dt, DataTypeDeclarationKind::Structure);

    assert_eq!(
        subrange_element(inline_array(&structure.elements[0].init)),
        (ElementaryTypeName::USINT, "1".into(), "9".into())
    );
}

// A reference element names its target: there is no reference to a
// subrange spelled in place.
#[test]
fn parse_when_array_of_ref_to_inline_subrange_then_error() {
    let result = parse_program(
        "PROGRAM main
VAR
    a : ARRAY[1..3] OF REF_TO UINT(1..10);
END_VAR
END_PROGRAM",
        &FileId::default(),
        &CompilerOptions {
            allow_ref_to: true,
            ..CompilerOptions::default()
        },
    );

    assert!(result.is_err());
}
