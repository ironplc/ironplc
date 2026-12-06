//! Enumerated values written `Type#value` in an expression.

use super::common::*;
use dsl::common::EnumeratedValue;

/// The value of the only assignment of a function block whose body is
/// `statement`.
fn assigned(statement: &str) -> Expr {
    let source = format!(
        "FUNCTION_BLOCK FB
VAR c : COLOR; b : BOOL; END_VAR
{statement}
END_FUNCTION_BLOCK"
    );
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default())
        .unwrap_or_else(|d| panic!("Parse failed: {d:?}"));
    extract_assignment_value(&library)
}

fn color(value: &str) -> EnumeratedValue {
    EnumeratedValue {
        type_name: Some(TypeName::from("COLOR")),
        value: Id::from(value),
        dotted: false,
        explicit_value: None,
    }
}

#[test]
fn parse_when_assignment_value_is_qualified_enumerated_value_then_enumerated_value_with_type() {
    let value = assigned("c := COLOR#GREEN;");

    assert_eq!(
        cast!(&value.kind, ExprKind::EnumeratedValue),
        &color("GREEN")
    );
}

#[test]
fn parse_when_comparison_operand_is_qualified_enumerated_value_then_enumerated_value_with_type() {
    let value = assigned("b := c = COLOR#RED;");

    let compare = cast!(&value.kind, ExprKind::Compare);
    assert_eq!(
        cast!(&compare.right.kind, ExprKind::EnumeratedValue),
        &color("RED")
    );
}

#[test]
fn parse_when_call_argument_is_qualified_enumerated_value_then_enumerated_value_with_type() {
    let value = assigned("b := F(c := COLOR#RED);");

    let call = cast!(&value.kind, ExprKind::Function);
    let ParamAssignmentKind::NamedInput(input) = &call.param_assignment[0] else {
        panic!("expected a named input");
    };
    assert_eq!(
        cast!(&input.expr.kind, ExprKind::EnumeratedValue),
        &color("RED")
    );
}

// A located variable's initial value is read with `expression()` first, so
// `Type#value` parses there as an expression too. It is still the
// variable's enumerated initial value, not a constant expression (P4037).
#[test]
fn parse_when_located_variable_initial_value_is_qualified_enumerated_value_then_enumerated_initializer(
) {
    let library = parse_text(
        "PROGRAM main
VAR c AT %MW0 : COLOR := COLOR#GREEN; END_VAR
END_PROGRAM",
    );

    let program = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let init = cast!(
        &program.variables[0].initializer,
        InitialValueAssignmentKind::EnumeratedType
    );
    assert_eq!(init.type_name, TypeName::from("COLOR"));
    assert_eq!(init.initial_value, Some(color("GREEN")));
}
