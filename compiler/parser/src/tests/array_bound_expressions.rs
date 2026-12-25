//! Array bounds written as constant expressions (`ARRAY[0..N - 1]`).
//!
//! The parser keeps such a bound as `SignedIntegerRef::Expression`; the
//! analyzer evaluates it and gates it (`xform_resolve_constant_expressions`).
//! A bound that is a whole literal or a whole name keeps its plain form.

use super::common::*;
use dsl::common::SignedIntegerRef;

/// The subranges of the first variable of the first POU in `source`.
fn ranges(source: &str) -> Vec<dsl::common::Subrange> {
    let result = parse_program(source, &FileId::default(), &CompilerOptions::default());
    let library = result.expect("parse");
    let prog = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let arr = cast!(
        &prog.variables[0].initializer,
        InitialValueAssignmentKind::Array
    );
    let subranges = cast!(&arr.spec, SpecificationKind::Inline);
    fixed_bounds(subranges).to_vec()
}

fn program_with_bounds(bounds: &str) -> String {
    format!(
        "PROGRAM main
VAR
    a : ARRAY[{bounds}] OF INT;
END_VAR
END_PROGRAM"
    )
}

#[rstest]
#[case::difference("0..N - 1")]
#[case::parenthesised("0..(N - 1)")]
#[case::product("0..N * 2")]
#[case::mixed("0..2 * M - 1")]
fn parse_when_upper_bound_is_expression_then_expression_bound(#[case] bounds: &str) {
    let ranges = ranges(&program_with_bounds(bounds));
    assert_eq!(ranges.len(), 1);
    assert!(matches!(ranges[0].start, SignedIntegerRef::Literal(_)));
    assert!(matches!(ranges[0].end, SignedIntegerRef::Expression(_)));
}

#[test]
fn parse_when_lower_bound_is_expression_then_expression_bound() {
    let ranges = ranges(&program_with_bounds("-N..N + 1"));
    assert!(matches!(ranges[0].start, SignedIntegerRef::Expression(_)));
    assert!(matches!(ranges[0].end, SignedIntegerRef::Expression(_)));
}

#[test]
fn parse_when_bounds_are_literal_and_name_then_plain_bounds() {
    let ranges = ranges(&program_with_bounds("-1..N, 0..15"));
    assert_eq!(ranges.len(), 2);
    assert!(matches!(ranges[0].start, SignedIntegerRef::Literal(_)));
    assert!(matches!(ranges[0].end, SignedIntegerRef::Constant(_)));
    assert!(matches!(ranges[1].end, SignedIntegerRef::Literal(_)));
}

#[test]
fn parse_when_expression_bound_in_second_dimension_then_expression_bound() {
    let ranges = ranges(&program_with_bounds("1..2, 0..N - 1"));
    assert_eq!(ranges.len(), 2);
    assert!(matches!(ranges[1].end, SignedIntegerRef::Expression(_)));
}

#[test]
fn parse_when_case_label_is_expression_then_error() {
    // Only array bounds take an expression; CASE labels keep subrange().
    let source = "
PROGRAM main
VAR x : INT; y : INT; END_VAR
CASE x OF
    0..N - 1: y := 1;
END_CASE;
END_PROGRAM";
    let result = parse_program(source, &FileId::default(), &CompilerOptions::default());
    assert!(result.is_err());
}

#[test]
fn parse_when_subrange_type_bound_is_expression_then_error() {
    let source = "TYPE R : INT (0..N - 1); END_TYPE";
    let result = parse_program(source, &FileId::default(), &CompilerOptions::default());
    assert!(result.is_err());
}
