//! A constant expression as the length of a string (`STRING[N * 2]`). The
//! grammar recognizes it in every dialect; the analyzer enforces
//! `--allow-string-length-expression`.

use super::common::*;
use dsl::common::IntegerRef;

fn declared_length(length: &str) -> IntegerRef {
    let source = format!("PROGRAM main VAR s : STRING{length}; END_VAR END_PROGRAM");
    let options = CompilerOptions {
        allow_paren_string_length: true,
        ..CompilerOptions::default()
    };
    let library = parse_program(&source, &FileId::default(), &options).unwrap();
    let program = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let string = cast!(
        &program.variables[0].initializer,
        InitialValueAssignmentKind::String
    );
    string.length.clone().unwrap()
}

#[rstest]
#[case::brackets("[N * 2]")]
#[case::literals("[20 * 2]")]
#[case::parentheses("(N * 2)")]
#[case::grouped("[(N)]")]
fn parse_when_string_length_is_expression_then_expression(#[case] length: &str) {
    assert!(matches!(declared_length(length), IntegerRef::Expression(_)));
}

/// A length that is a whole literal or name keeps its plain form.
#[test]
fn parse_when_string_length_is_literal_or_name_then_plain() {
    assert!(matches!(declared_length("[20]"), IntegerRef::Literal(_)));
    assert!(matches!(declared_length("[ N ]"), IntegerRef::Constant(_)));
}

#[test]
fn parse_when_string_type_length_is_expression_then_expression() {
    let library = parse_text("TYPE T : STRING[N * 2] := 'a'; END_TYPE");
    let declaration = cast!(
        &library.elements[0],
        LibraryElementKind::DataTypeDeclaration
    );
    let string = cast!(declaration, DataTypeDeclarationKind::String);
    assert!(matches!(string.length, IntegerRef::Expression(_)));
}
