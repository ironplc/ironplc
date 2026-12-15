//! A bound that names a constant through a named global variable list
//! (`UINT(0..GVL.N)`, `ARRAY[1..GVL.N]`), as TwinCAT programs size types
//! from a `.TcGVL`.
//!
//! The parser keeps such a bound as `SignedIntegerRef::Expression` holding
//! the structured variable `GVL.N`; the analyzer resolves and gates it
//! (`xform_resolve_constant_expressions`). A subrange type takes only the
//! qualified name, not an expression over it.

use super::common::*;
use dsl::common::{SignedIntegerRef, Subrange};

fn parse(source: &str) -> Result<Library, Diagnostic> {
    parse_program(source, &FileId::default(), &CompilerOptions::default())
}

/// The subrange of the first variable of the first program in `source`.
fn variable_subrange(source: &str) -> Subrange {
    let library = parse(source).expect("parse");
    let prog = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let sub = cast!(
        &prog.variables[0].initializer,
        InitialValueAssignmentKind::Subrange
    );
    cast!(&sub.spec, SpecificationKind::Inline).subrange.clone()
}

fn program(variable: &str) -> String {
    format!("PROGRAM main\nVAR\n    {variable}\nEND_VAR\nEND_PROGRAM")
}

/// `(list, constant)` when `bound` is a constant reached through a list.
fn list_and_name(bound: &SignedIntegerRef) -> (String, String) {
    let expr = cast!(bound, SignedIntegerRef::Expression);
    let variable = cast!(&expr.kind, ExprKind::Variable);
    let symbolic = cast!(variable, Variable::Symbolic);
    let structured = cast!(symbolic, SymbolicVariableKind::Structured);
    let list = cast!(structured.record.as_ref(), SymbolicVariableKind::Named);
    (list.name.to_string(), structured.field.to_string())
}

#[test]
fn parse_when_subrange_upper_bound_is_list_constant_then_qualified_bound() {
    let subrange = variable_subrange(&program("s : UINT(0..GVL.N);"));
    assert!(matches!(subrange.start, SignedIntegerRef::Literal(_)));
    assert_eq!(
        list_and_name(&subrange.end),
        ("GVL".to_owned(), "N".to_owned())
    );
}

#[test]
fn parse_when_subrange_lower_bound_is_list_constant_then_qualified_bound() {
    let subrange = variable_subrange(&program("s : INT(GVL.A..GVL.B);"));
    assert_eq!(
        list_and_name(&subrange.start),
        ("GVL".to_owned(), "A".to_owned())
    );
    assert_eq!(
        list_and_name(&subrange.end),
        ("GVL".to_owned(), "B".to_owned())
    );
}

#[test]
fn parse_when_subrange_with_list_bound_has_initial_value_then_initial_value() {
    let library = parse(&program("s : UINT(0..GVL.N) := 3;")).expect("parse");
    let prog = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let sub = cast!(
        &prog.variables[0].initializer,
        InitialValueAssignmentKind::Subrange
    );
    assert_eq!(sub.initial_value.as_ref().unwrap().value.value, 3);
}

#[test]
fn parse_when_array_bound_is_list_constant_then_qualified_bound() {
    let library = parse(&program("a : ARRAY[1..GVL.N] OF INT;")).expect("parse");
    let prog = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let arr = cast!(
        &prog.variables[0].initializer,
        InitialValueAssignmentKind::Array
    );
    let subranges = cast!(&arr.spec, SpecificationKind::Inline);
    assert_eq!(
        list_and_name(&subranges.ranges[0].end),
        ("GVL".to_owned(), "N".to_owned())
    );
}

#[rstest]
#[case::expression_over_list_constant("s : UINT(0..GVL.N - 1);")]
#[case::two_level_name("s : UINT(0..Lib.GVL.N);")]
fn parse_when_subrange_bound_is_not_a_list_constant_then_error(#[case] variable: &str) {
    assert!(parse(&program(variable)).is_err());
}

#[test]
fn parse_when_case_label_range_names_list_constant_then_error() {
    // CASE labels keep the plain subrange rule.
    let source = "
PROGRAM main
VAR x : INT; y : INT; END_VAR
CASE x OF
    0..GVL.N: y := 1;
END_CASE;
END_PROGRAM";
    assert!(parse(source).is_err());
}
