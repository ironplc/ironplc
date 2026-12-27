//! An integer written with its type where Edition 2 takes a plain one: a
//! `CASE` label (`INT#5:`), a bound of one (`INT#5..INT#7:`) and the default
//! of a subrange (`INT(1..5) := INT#3`). The grammar recognizes each in every
//! dialect; the analyzer enforces `--allow-typed-case-labels` and
//! `--allow-typed-subrange-default`.

use super::common::*;
use dsl::common::{
    IntegerLiteral, IntegerTypeName, SignedIntegerRef, SubrangeInitialValueAssignment,
};

/// The labels of the first group of `CASE n OF {labels}: ...`.
fn labels(labels: &str, options: &CompilerOptions) -> Vec<CaseSelectionKind> {
    let source = format!(
        "FUNCTION_BLOCK fb
VAR n : INT; END_VAR
CASE n OF
    {labels}: n := 1;
END_CASE;
END_FUNCTION_BLOCK"
    );
    let library = parse_program(&source, &FileId::default(), options).unwrap();
    let fb = cast!(
        &library.elements[0],
        LibraryElementKind::FunctionBlockDeclaration
    );
    let body = &cast!(&fb.body, FunctionBlockBodyKind::Statements).body;
    cast!(&body[0], StmtKind::Case).statement_groups[0]
        .selectors
        .clone()
}

#[rstest]
#[case::integer("INT#5", "INT#5")]
#[case::negative("INT#-5", "INT#-5")]
#[case::radix("ULINT#16#FF", "ULINT#255")]
#[case::bit_string("WORD#16#5", "WORD#5")]
#[case::decimal_bit_string("WORD#5", "WORD#5")]
fn parse_when_case_label_has_type_then_typed_integer(#[case] label: &str, #[case] expected: &str) {
    let labels = labels(label, &CompilerOptions::default());
    assert_eq!(1, labels.len());
    let typed = cast!(&labels[0], CaseSelectionKind::TypedInteger);
    assert_eq!(expected, typed.to_string());
}

#[test]
fn parse_when_case_label_bounds_have_type_then_typed_bounds() {
    let labels = labels("INT#5..INT#7", &CompilerOptions::default());
    let range = cast!(&labels[0], CaseSelectionKind::Subrange);
    assert_eq!(
        "INT#5",
        cast!(&range.start, SignedIntegerRef::Typed).to_string()
    );
    assert_eq!(
        "INT#7",
        cast!(&range.end, SignedIntegerRef::Typed).to_string()
    );
}

/// The bounds of a typed range with a radix are the typed label's extension,
/// not the radix label's.
#[test]
fn parse_when_typed_bounds_have_radix_then_not_a_radix_bound() {
    let labels = labels("WORD#16#1..WORD#16#F", &CompilerOptions::default());
    assert!(matches!(labels[0], CaseSelectionKind::Subrange(_)));
}

/// Filling in the statement of an empty branch leaves the label whole.
#[test]
fn parse_when_empty_branch_before_typed_label_then_two_groups() {
    let library = parse_program(
        "PROGRAM main
VAR n : INT; END_VAR
CASE n OF
    INT#1:
    INT#2: n := 1;
END_CASE
END_PROGRAM",
        &FileId::default(),
        &with_missing_semicolon_flag(),
    )
    .unwrap();
    let program = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let body = &cast!(&program.body, FunctionBlockBodyKind::Statements).body;
    assert_eq!(2, cast!(&body[0], StmtKind::Case).statement_groups.len());
}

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
