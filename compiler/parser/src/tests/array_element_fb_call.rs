//! A call of an element of an array of function block instances
//! (`timers[i](...)`): the call's instance is the element's variable
//! reference. The grammar recognizes it in every dialect; the analyzer
//! enforces `--allow-array-element-fb-call`.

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

/// The expressions of a subscript list, written as the source spells them.
fn subscripts(step: &PathStep) -> Vec<String> {
    cast!(step, PathStep::Subscript)
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn parse_when_element_called_then_instance_is_name_and_subscript() {
    let body = parse_body("timers[i](IN := TRUE);");

    let call = fb_call(&body[0]);
    assert_eq!(PathHead::Named(Id::from("timers")), call.instance.head);
    assert_eq!(1, call.instance.steps.len());
    assert_eq!(vec!["i"], subscripts(&call.instance.steps[0]));
    assert_eq!(1, call.params.len());
}

#[test]
fn parse_when_element_of_two_dimensional_array_called_then_one_subscript_list() {
    let body = parse_body("grid[1, j](IN := TRUE);");

    let call = fb_call(&body[0]);
    assert_eq!(1, call.instance.steps.len());
    assert_eq!(vec!["1", "j"], subscripts(&call.instance.steps[0]));
}

#[test]
fn parse_when_element_of_array_of_arrays_called_then_subscript_list_per_array() {
    let body = parse_body("rows[1][2]();");

    let call = fb_call(&body[0]);
    assert_eq!(2, call.instance.steps.len());
    assert_eq!(vec!["1"], subscripts(&call.instance.steps[0]));
    assert_eq!(vec!["2"], subscripts(&call.instance.steps[1]));
}

#[test]
fn parse_when_element_of_field_called_then_field_then_subscript() {
    let body = parse_body("line.timers[2]();");

    let call = fb_call(&body[0]);
    assert_eq!(PathHead::Named(Id::from("line")), call.instance.head);
    assert_eq!(PathStep::Field(Id::from("timers")), call.instance.steps[0]);
    assert_eq!(vec!["2"], subscripts(&call.instance.steps[1]));
}

#[test]
fn parse_when_field_of_element_called_then_method_call() {
    let body = parse_body("timers[2].Reset();");

    let call = cast!(&body[0], StmtKind::MethodCall);
    assert_eq!("timers[2]", call.receiver.to_string());
    assert_eq!(Id::from("Reset"), call.method);
}

#[test]
fn parse_when_name_called_then_instance_is_name_alone() {
    let body = parse_body("timer(IN := TRUE);");

    let call = fb_call(&body[0]);
    assert_eq!(Some(&Id::from("timer")), call.instance.as_named());
}

// A call through a dereference is not an element call, and is not parsed.
#[test]
fn parse_when_dereference_called_then_syntax_error() {
    let source = "
PROGRAM main
p^(IN := TRUE);
END_PROGRAM";

    let result = parse_program(source, &FileId::default(), &CompilerOptions::default());

    assert_eq!(
        "P0002",
        result.unwrap_err().code,
        "a call through a dereference stays a syntax error"
    );
}
