//! A call of the function block instance a pointer or reference refers to
//! (`p^(...)`): the call's instance is the variable reference followed by a
//! dereference for each caret. The grammar recognizes it in every dialect;
//! what it dereferences needs a type that its own flag gates.

use super::common::*;

/// Parses `body` as the statements of a program. The parser does not resolve
/// names, so no variable is declared.
fn parse_body(body: &str) -> Vec<StmtKind> {
    let source = format!(
        "
PROGRAM main
{body}
END_PROGRAM"
    );
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let program = library
        .elements
        .iter()
        .find_map(|e| match e {
            LibraryElementKind::ProgramDeclaration(program) => Some(program),
            _ => None,
        })
        .unwrap();
    cast!(&program.body, FunctionBlockBodyKind::Statements)
        .body
        .clone()
}

/// The function block call `statement` is.
fn fb_call(statement: &StmtKind) -> &FbCall {
    cast!(statement, StmtKind::FbCall)
}

#[test]
fn parse_when_dereference_called_then_instance_is_name_and_deref() {
    let body = parse_body("p^(IN := TRUE, Q => q);");

    let call = fb_call(&body[0]);
    assert_eq!(PathHead::Named(Id::from("p")), call.instance.head);
    assert_eq!(vec![PathStep::Deref], call.instance.steps);
    assert_eq!(2, call.params.len());
}

#[test]
fn parse_when_two_carets_then_two_derefs() {
    let body = parse_body("pp^^();");

    let call = fb_call(&body[0]);
    assert_eq!(vec![PathStep::Deref, PathStep::Deref], call.instance.steps);
}

#[test]
fn parse_when_field_dereferenced_then_field_then_deref() {
    let body = parse_body("G.p^();");

    let call = fb_call(&body[0]);
    assert_eq!(PathHead::Named(Id::from("G")), call.instance.head);
    assert_eq!(
        vec![PathStep::Field(Id::from("p")), PathStep::Deref],
        call.instance.steps
    );
}

#[test]
fn parse_when_element_dereferenced_then_subscript_then_deref() {
    let body = parse_body("ps[i]^();");

    let call = fb_call(&body[0]);
    assert_eq!(2, call.instance.steps.len());
    assert!(matches!(call.instance.steps[0], PathStep::Subscript(_)));
    assert_eq!(PathStep::Deref, call.instance.steps[1]);
}

#[test]
fn parse_when_dereference_assigned_then_assignment_not_call() {
    let body = parse_body("p^ := 1;");

    assert!(matches!(body[0], StmtKind::Assignment(_)));
}
