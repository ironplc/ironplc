//! A function declared without a return type, `FUNCTION F` followed
//! directly by its variables or its body: the grammar accepts it in every
//! dialect, with no return type (the analyzer gates it on
//! `--allow-function-without-return-type`).

use super::common::*;

fn function(source: &str) -> FunctionDeclaration {
    let mut library = parse_program(source, &FileId::default(), &CompilerOptions::default())
        .unwrap_or_else(|e| panic!("Parse failed: {e:?}"));
    cast!(
        library.elements.remove(0),
        LibraryElementKind::FunctionDeclaration
    )
}

#[test]
fn parse_when_function_without_return_type_then_no_return_type() {
    let function = function(
        "FUNCTION F
VAR_INPUT
  a : INT;
END_VAR
VAR
  b : INT;
END_VAR
b := a;
END_FUNCTION",
    );

    assert_eq!(function.name, Id::from("F"));
    assert_eq!(function.return_type, None);
    assert_eq!(function.variables.len(), 2);
    assert_eq!(function.body.len(), 1);
}

/// TcUnit's `RUN` declares no variables: the body follows the name.
#[test]
fn parse_when_function_without_return_type_or_variables_then_body_follows_name() {
    let function = function(
        "FUNCTION RUN
x.y();
END_FUNCTION",
    );

    assert_eq!(function.return_type, None);
    assert!(function.variables.is_empty());
    assert_eq!(function.body.len(), 1);
}

/// A comment between the name and the variables is not a return type.
#[test]
fn parse_when_comment_after_name_then_no_return_type() {
    let function = function(
        "FUNCTION F (* no result *)
VAR_INPUT
  a : INT;
END_VAR
a := 1;
END_FUNCTION",
    );

    assert_eq!(function.return_type, None);
    assert_eq!(function.variables.len(), 1);
}
