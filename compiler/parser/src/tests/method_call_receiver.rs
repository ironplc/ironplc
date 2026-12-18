//! OOP extension: a method call whose receiver is a variable reference that
//! follows fields, subscripts and dereferences (`axis.drive.M()`,
//! `ps[i]^.M()`), in statement and in expression position.

use super::common::*;

/// Parses `body` as the statements of a function block's body, and returns
/// them. The parser does not resolve names, so no variable is declared.
fn parse_body(body: &str) -> Vec<StmtKind> {
    let source = format!(
        "
FUNCTION_BLOCK FB_Axis
{body}
END_FUNCTION_BLOCK"
    );
    let library = parse_program(&source, &FileId::default(), &opts_with_fb_inheritance()).unwrap();
    let block = library
        .elements
        .iter()
        .find_map(|e| match e {
            LibraryElementKind::FunctionBlockDeclaration(fb) => Some(fb),
            _ => None,
        })
        .unwrap();
    cast!(&block.body, FunctionBlockBodyKind::Statements)
        .body
        .clone()
}

/// The method call `statement` is, as a statement.
fn call_statement(statement: &StmtKind) -> &MethodCall {
    cast!(statement, StmtKind::MethodCall)
}

/// The method call `statement` assigns.
fn assigned_call(statement: &StmtKind) -> &MethodCall {
    cast!(
        &cast!(statement, StmtKind::Assignment).value.kind,
        ExprKind::MethodCall
    )
}

/// The receiver of `call`, written as the variable reference it is.
fn receiver(call: &MethodCall) -> String {
    call.receiver.to_string()
}

#[test]
fn parse_when_nested_field_receiver_then_method_call() {
    let body = parse_body("axis.drive.Start();");

    let call = call_statement(&body[0]);
    assert_eq!("axis.drive", receiver(call));
    assert_eq!(Id::from("Start"), call.method);
    assert_eq!(
        vec![PathStep::Field(Id::from("drive"))],
        call.receiver.steps
    );
}

#[test]
fn parse_when_pointer_receiver_then_method_call_through_deref() {
    let body = parse_body("p^.Start();");

    let call = call_statement(&body[0]);
    assert_eq!("p^", receiver(call));
    assert_eq!(vec![PathStep::Deref], call.receiver.steps);
    assert!(call.receiver.is_through_deref());
}

#[test]
fn parse_when_array_element_receiver_then_method_call() {
    let body = parse_body("motors[i].Start();");

    let call = call_statement(&body[0]);
    assert_eq!("motors[i]", receiver(call));
    assert!(!call.receiver.is_through_deref());
}

#[test]
fn parse_when_element_of_array_of_pointers_receiver_then_method_call() {
    let body = parse_body("ps[i]^.Start(amount := 1);");

    let call = call_statement(&body[0]);
    assert_eq!("ps[i]^", receiver(call));
    assert_eq!(1, call.params.len());
}

#[test]
fn parse_when_self_ref_then_field_receiver_then_method_call() {
    let body = parse_body("THIS^.axis.Start();");

    let call = call_statement(&body[0]);
    assert_eq!("THIS^.axis", receiver(call));
    assert!(call.receiver.as_self_ref().is_none());
    assert!(matches!(call.receiver.head, PathHead::SelfRef(_)));
}

#[test]
fn parse_when_chained_receiver_then_steps_in_source_order() {
    let body = parse_body("a[i]^.b.Start();");

    let call = call_statement(&body[0]);
    assert_eq!("a[i]^.b", receiver(call));
    assert_eq!(3, call.receiver.steps.len());
    assert!(matches!(call.receiver.steps[0], PathStep::Subscript(_)));
    assert_eq!(PathStep::Deref, call.receiver.steps[1]);
    assert_eq!(PathStep::Field(Id::from("b")), call.receiver.steps[2]);
}

#[test]
fn parse_when_pointer_receiver_assigned_then_value_is_method_call() {
    let body = parse_body("r := p^.Rate();");

    assert_eq!("p^", receiver(assigned_call(&body[0])));
}

#[test]
fn parse_when_pointer_receiver_is_operand_then_method_call_in_expression() {
    let body = parse_body("r := ps[i]^.Rate() + 1;");

    let value = &cast!(&body[0], StmtKind::Assignment).value;
    let binary = cast!(&value.kind, ExprKind::BinaryOp);
    let call = cast!(&binary.left.kind, ExprKind::MethodCall);
    assert_eq!("ps[i]^", receiver(call));
}

#[test]
fn parse_when_pointer_receiver_is_if_condition_then_method_call() {
    let body = parse_body("IF p^.Done() THEN r := 1; END_IF;");

    let condition = &cast!(&body[0], StmtKind::If).expr;
    assert_eq!("p^", receiver(cast!(&condition.kind, ExprKind::MethodCall)));
}

#[test]
fn parse_when_pointer_receiver_is_for_bound_then_method_call() {
    let body = parse_body("FOR i := 1 TO p^.Count() BY 1 DO r := i; END_FOR;");

    let bound = &cast!(&body[0], StmtKind::For).to;
    assert_eq!("p^", receiver(cast!(&bound.kind, ExprKind::MethodCall)));
}

#[test]
fn parse_when_whitespace_and_comments_between_elements_then_same_receiver() {
    let tight = parse_body("ps[i]^.drive.Start();");
    let loose = parse_body("ps (* a *) [ i ] ^ . drive\n . Start ( );");

    assert_eq!(
        receiver(call_statement(&tight[0])),
        receiver(call_statement(&loose[0]))
    );
}

/// A chain that ends in a subscript calls the element it names, so it is a
/// function block call (`array_element_fb_call.rs`), not a method call.
#[test]
fn parse_when_chain_ends_in_subscript_then_not_method_call() {
    let body = parse_body("a[i](x := 1);");

    assert!(matches!(body[0], StmtKind::FbCall(_)));
}

#[test]
fn parse_when_chain_ends_in_deref_then_not_method_call() {
    let source = "
FUNCTION_BLOCK FB_Axis
p^();
END_FUNCTION_BLOCK";

    assert!(parse_program(source, &FileId::default(), &opts_with_fb_inheritance()).is_err());
}

#[test]
fn parse_when_chain_ends_in_bit_access_then_not_method_call() {
    let source = "
FUNCTION_BLOCK FB_Axis
x.3();
END_FUNCTION_BLOCK";

    assert!(parse_program(source, &FileId::default(), &opts_with_fb_inheritance()).is_err());
}

#[test]
fn parse_when_bit_access_inside_receiver_then_not_method_call() {
    let source = "
FUNCTION_BLOCK FB_Axis
x.3.Start();
END_FUNCTION_BLOCK";

    assert!(parse_program(source, &FileId::default(), &opts_with_fb_inheritance()).is_err());
}

#[test]
fn parse_when_receiver_and_method_then_call_spans_receiver_through_parenthesis() {
    let body = parse_body("ps[i]^.Start();");

    let call = call_statement(&body[0]);
    assert_eq!(24, call.position.start);
    assert_eq!(38, call.position.end);
}
