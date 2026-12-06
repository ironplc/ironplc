//! An array initializer whose elements are structure initializers,
//! `[(a := 1), (a := 2)]` (IEC 61131-3 `array_initial_element`, which may be
//! a `structure_initialization`).
//!
//! The parser records each such element as the fields it names; the
//! analyzer applies them over the structure's defaults. These tests pin the
//! shape in each position an array initializer reaches.
use super::common::*;
use dsl::common::{ArrayInitialElementKind, StructInitialValueAssignmentKind};

/// Parses `source` with the default options.
fn parse(source: &str) -> Library {
    parse_program(source, &FileId::default(), &CompilerOptions::default())
        .unwrap_or_else(|e| panic!("Source did not parse: {e:?}\n{source}"))
}

/// The values of the array initializer of the first variable of the first
/// program in `library`.
fn program_array_values(library: &Library) -> &Vec<ArrayInitialElementKind> {
    let program = library
        .elements
        .iter()
        .find_map(|element| match element {
            LibraryElementKind::ProgramDeclaration(p) => Some(p),
            _ => None,
        })
        .expect("no program");
    let array = cast!(
        &program.variables[0].initializer,
        InitialValueAssignmentKind::Array
    );
    &array.initial_values
}

/// The names of the fields `element`, a structure element, initializes.
fn field_names(element: &ArrayInitialElementKind) -> Vec<&str> {
    let fields = cast!(element, ArrayInitialElementKind::Structure);
    fields
        .iter()
        .map(|field| field.name.original().as_str())
        .collect()
}

#[test]
fn parse_when_array_variable_has_structure_values_then_structure_elements() {
    let library = parse(
        "PROGRAM main VAR x : ARRAY[1..2] OF S := [(a := 1), (a := 2, b := 3)]; END_VAR END_PROGRAM",
    );

    let values = program_array_values(&library);

    assert_eq!(2, values.len());
    assert_eq!(vec!["a"], field_names(&values[0]));
    assert_eq!(vec!["a", "b"], field_names(&values[1]));
}

#[test]
fn parse_when_structure_value_is_repeated_then_repeated_structure_element() {
    let library = parse(
        "PROGRAM main VAR x : ARRAY[1..3] OF S := [2((a := 5)), (a := 6)]; END_VAR END_PROGRAM",
    );

    let values = program_array_values(&library);

    assert_eq!(2, values.len());
    let repeated = cast!(&values[0], ArrayInitialElementKind::Repeated);
    assert_eq!(2, repeated.size.value);
    let inner = repeated.init.as_ref().as_ref().expect("no repeated value");
    assert_eq!(vec!["a"], field_names(inner));
}

#[test]
fn parse_when_structure_value_has_nested_values_then_nested_field_values() {
    let library = parse(
        "PROGRAM main VAR x : ARRAY[1..2] OF S := [(p := (x := 2), v := [4, 5])]; END_VAR END_PROGRAM",
    );

    let values = program_array_values(&library);

    let fields = cast!(&values[0], ArrayInitialElementKind::Structure);
    assert!(matches!(
        fields[0].init,
        StructInitialValueAssignmentKind::Structure(_)
    ));
    let elements = cast!(&fields[1].init, StructInitialValueAssignmentKind::Array);
    assert_eq!(2, elements.len());
}

#[test]
fn parse_when_array_type_has_structure_values_then_structure_elements() {
    let library = parse("TYPE A : ARRAY[1..2] OF S := [(a := 1), (a := 2)]; END_TYPE");

    let array = cast!(
        cast!(
            library.elements.last().unwrap(),
            LibraryElementKind::DataTypeDeclaration
        ),
        DataTypeDeclarationKind::Array
    );

    assert_eq!(2, array.init.len());
    assert_eq!(vec!["a"], field_names(&array.init[1]));
}

#[test]
fn parse_when_structure_initializer_member_has_structure_values_then_structure_elements() {
    let library =
        parse("PROGRAM main VAR h : H := (items := [(a := 3), (a := 4)]); END_VAR END_PROGRAM");
    let program = cast!(
        library.elements.last().unwrap(),
        LibraryElementKind::ProgramDeclaration
    );
    let structure = cast!(
        &program.variables[0].initializer,
        InitialValueAssignmentKind::LateResolvedType
    );

    let members = cast!(
        structure.initial_value.as_ref().expect("no members"),
        LateResolvedInitialValue::Members
    );
    let elements = cast!(&members[0].init, StructInitialValueAssignmentKind::Array);

    assert_eq!(2, elements.len());
    assert_eq!(vec!["a"], field_names(&elements[0]));
}
