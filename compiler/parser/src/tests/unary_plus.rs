//! Unary plus, `+x`: the grammar recognizes it in every dialect as
//! `UnaryOp::Pos` (the analyzer gates it on `--allow-unary-plus`), except
//! where the sign is written directly against decimal digits, which is the
//! standard signed literal.

use super::common::*;

/// The value assigned by `a := <expression>;` in a function block.
fn assigned(expression: &str) -> Expr {
    let source = format!(
        "FUNCTION_BLOCK fb
VAR
    a : LREAL;
    x : LREAL;
END_VAR
a := {expression};
END_FUNCTION_BLOCK"
    );
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default());
    assert!(library.is_ok(), "Parse failed: {:?}", library.err());
    extract_assignment_value(&library.unwrap())
}

#[rstest]
#[case::variable("+x")]
#[case::spaced_literal("+    0.5")]
#[case::spaced_integer("+ 5")]
#[case::group("+(x * 2.0)")]
#[case::radix_literal("+16#FF")]
fn parse_when_plus_before_operand_then_unary_plus(#[case] expression: &str) {
    let value = assigned(expression);

    let unary = cast!(&value.kind, ExprKind::UnaryOp);
    assert_eq!(unary.op, UnaryOp::Pos);
}

#[rstest]
#[case::integer("+5")]
#[case::real("+0.5")]
#[case::exponent("+1.0E3")]
fn parse_when_plus_against_digits_then_signed_literal(#[case] expression: &str) {
    let value = assigned(expression);

    assert!(
        matches!(value.kind, ExprKind::Const(_)),
        "expected a literal, got {:?}",
        value.kind
    );
}

#[test]
fn parse_when_spaced_unary_plus_in_product_then_applies_to_first_factor() {
    // `( +    0.5 * x)` is `(+0.5) * x`, as `( -    0.5 * x)` is `(-0.5) * x`.
    let value = assigned("+    0.5 * x");

    let binary = cast!(&value.kind, ExprKind::BinaryOp);
    assert_eq!(binary.op, Operator::Mul);
    let unary = cast!(&binary.left.kind, ExprKind::UnaryOp);
    assert_eq!(unary.op, UnaryOp::Pos);
}
