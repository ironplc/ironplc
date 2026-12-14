//! An array initializer whose elements are array initializers,
//! `[[1, 2], [3, 4]]` (IEC 61131-3 `array_initial_element`, which may be an
//! `array_initialization`).
//!
//! The parser records each such element as the elements it lists; the
//! analyzer lists them flat when it completes the initializer. These tests
//! pin the shape in each position an array initializer reaches.
use super::common::*;
use dsl::common::{ArrayInitialElementKind, StructInitialValueAssignmentKind};

/// Parses `source` with the default options.
fn parse(source: &str) -> Library {
    parse_program(source, &FileId::default(), &CompilerOptions::default())
        .unwrap_or_else(|e| panic!("Source did not parse: {e:?}\n{source}"))
}

/// The values of the array initializer of the first variable of the last
/// program in `library`.
fn program_array_values(library: &Library) -> &Vec<ArrayInitialElementKind> {
    let program = cast!(
        library.elements.last().unwrap(),
        LibraryElementKind::ProgramDeclaration
    );
    let array = cast!(
        &program.variables[0].initializer,
        InitialValueAssignmentKind::Array
    );
    &array.initial_values
}

/// The number of elements `element`, an array element, lists.
fn listed(element: &ArrayInitialElementKind) -> usize {
    cast!(element, ArrayInitialElementKind::Array).len()
}

#[test]
fn parse_when_array_variable_has_array_values_then_array_elements() {
    let library = parse(
        "PROGRAM main VAR a : ARRAY[0..1] OF ROW := [[10, 20, 30], [40, 50]]; END_VAR END_PROGRAM",
    );

    let values = program_array_values(&library);

    assert_eq!(2, values.len());
    assert_eq!(3, listed(&values[0]));
    assert_eq!(2, listed(&values[1]));
    let first = cast!(&values[0], ArrayInitialElementKind::Array);
    assert!(matches!(first[0], ArrayInitialElementKind::Constant(_)));
}

#[test]
fn parse_when_array_value_is_repeated_then_repeated_array_element() {
    let library = parse(
        "PROGRAM main VAR a : ARRAY[0..2] OF ROW := [2([1, 2, 3]), 1()]; END_VAR END_PROGRAM",
    );

    let values = program_array_values(&library);

    assert_eq!(2, values.len());
    let repeated = cast!(&values[0], ArrayInitialElementKind::Repeated);
    assert_eq!(2, repeated.size.value);
    let inner = repeated.init.as_ref().as_ref().expect("no repeated value");
    assert_eq!(3, listed(inner));
}

#[test]
fn parse_when_array_values_nest_twice_then_nested_array_elements() {
    let library = parse(
        "PROGRAM main VAR a : ARRAY[0..1] OF GRID := [[[1, 2], [3, 4]], [[5], 2([6])]]; END_VAR END_PROGRAM",
    );

    let values = program_array_values(&library);

    let second = cast!(&values[1], ArrayInitialElementKind::Array);
    assert_eq!(1, listed(&second[0]));
    assert!(matches!(second[1], ArrayInitialElementKind::Repeated(_)));
}

#[test]
fn parse_when_array_values_hold_structures_then_structure_elements_inside() {
    let library = parse(
        "PROGRAM main VAR a : ARRAY[0..1] OF PAIR := [[(x := 1), (x := 2)]]; END_VAR END_PROGRAM",
    );

    let values = program_array_values(&library);

    let inner = cast!(&values[0], ArrayInitialElementKind::Array);
    assert!(matches!(inner[0], ArrayInitialElementKind::Structure(_)));
}

#[test]
fn parse_when_array_type_has_array_values_then_array_elements() {
    let library = parse("TYPE A : ARRAY[1..2] OF ROW := [[1, 2], [3, 4]]; END_TYPE");

    let array = cast!(
        cast!(
            library.elements.last().unwrap(),
            LibraryElementKind::DataTypeDeclaration
        ),
        DataTypeDeclarationKind::Array
    );

    assert_eq!(2, array.init.len());
    assert_eq!(2, listed(&array.init[1]));
}

#[test]
fn parse_when_structure_initializer_member_has_array_values_then_array_elements() {
    let library = parse("PROGRAM main VAR h : H := (rows := [[1, 2], [3]]); END_VAR END_PROGRAM");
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
    assert_eq!(1, listed(&elements[1]));
}
