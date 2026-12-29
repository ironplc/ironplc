//! Tests for `Expr::expr_type`, the type of an expression's value by
//! identity.

use crate::semantic_context::SemanticContext;
use crate::semantic_type::SemanticType;
use crate::test_helpers::parse_and_resolve_types_with_options;
use ironplc_dsl::common::{GenericTypeName, IntegerLiteral, Library, SignedInteger, TypeName};
use ironplc_dsl::core::SourceSpan;
use ironplc_dsl::textual::{Assignment, ExprType};
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;
use spec_test_macro::spec_test;
use std::convert::Infallible;

/// Resolves `body` inside a program declaring one variable of each kind the
/// tests read, under edition 3 (which has `REF`).
fn resolve(body: &str) -> (Library, SemanticContext) {
    resolve_with(body, &CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3))
}

/// Resolves `body` as [`resolve`] does, under `options`.
fn resolve_with(body: &str, options: &CompilerOptions) -> (Library, SemanticContext) {
    let program = format!(
        "
TYPE
  MY_BYTE : BYTE := 0;
END_TYPE
PROGRAM main
VAR
  n : DINT;
  b : MY_BYTE;
  a : ARRAY[1..2] OF DINT;
  e : (RED, GREEN);
  r : REF_TO DINT;
END_VAR
  {body}
END_PROGRAM
"
    );
    parse_and_resolve_types_with_options(&program, options)
}

/// The `expr_type` of the value of the first assignment in `library`.
fn first_assigned_type(library: &Library) -> Option<ExprType> {
    struct First(Option<Option<ExprType>>);
    impl Visitor<Infallible> for First {
        type Value = ();
        fn visit_assignment(&mut self, node: &Assignment) -> Result<(), Infallible> {
            if self.0.is_none() {
                self.0 = Some(node.value.expr_type.clone());
            }
            Ok(())
        }
    }
    let mut first = First(None);
    let _ = first.walk(library);
    first.0.flatten()
}

fn concrete(expr_type: Option<ExprType>) -> ironplc_dsl::type_id::TypeId {
    match expr_type {
        Some(ExprType::Concrete(id)) => id,
        other => panic!("expected a concrete type, got {other:?}"),
    }
}

#[test]
fn apply_when_elementary_variable_then_concrete_elementary() {
    let (library, context) = resolve("n := n;");

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("DINT"))
    );
}

#[test]
fn apply_when_alias_variable_then_alias_type() {
    let (library, context) = resolve("n := b;");

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("MY_BYTE"))
    );
}

#[test]
fn apply_when_whole_anonymous_array_then_anonymous_array_type() {
    let (library, context) = resolve("n := a;");

    let id = concrete(first_assigned_type(&library));

    assert_eq!(context.types().name_of(id), None);
    assert!(matches!(
        context.types().get_by_id(id).unwrap().representation,
        SemanticType::Array { .. }
    ));
}

#[test]
fn apply_when_parenthesized_then_inner_type() {
    let (plain, _) = resolve("n := a;");
    let (grouped, _) = resolve("n := (a);");

    assert_eq!(first_assigned_type(&plain), first_assigned_type(&grouped));
}

#[test]
fn apply_when_inline_enumeration_then_anonymous_enumeration() {
    let (library, context) = resolve("n := e;");

    let id = concrete(first_assigned_type(&library));

    assert!(context
        .types()
        .get_by_id(id)
        .unwrap()
        .representation
        .is_enumeration());
}

#[test]
fn apply_when_arithmetic_then_concrete_operand_type() {
    let (library, context) = resolve("n := n + 1;");

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("DINT"))
    );
}

#[test]
fn apply_when_untyped_unsigned_integer_literal_then_unsigned_int_literal_category() {
    let (library, _) = resolve("n := 5;");

    assert_eq!(
        first_assigned_type(&library),
        Some(ExprType::Literal(GenericTypeName::UnsignedIntLiteral))
    );
}

#[test]
fn apply_when_untyped_based_integer_literal_then_unsigned_int_literal_category() {
    let (library, _) = resolve("n := 16#A5;");

    assert_eq!(
        first_assigned_type(&library),
        Some(ExprType::Literal(GenericTypeName::UnsignedIntLiteral))
    );
}

#[spec_test(REQ_ETR_analyzer_012)]
#[test]
fn untyped_integer_category_when_negative_literal_then_any_int() {
    let literal = IntegerLiteral {
        value: SignedInteger::new("-5", SourceSpan::default()).unwrap(),
        data_type: None,
    };

    assert_eq!(
        super::super::untyped_integer_category(&literal),
        GenericTypeName::AnyInt
    );
}

#[test]
fn apply_when_trunc_of_real_then_literal_any_int() {
    let (library, _) = resolve("n := TRUNC(1.5);");

    assert_eq!(
        first_assigned_type(&library),
        Some(ExprType::Literal(GenericTypeName::AnyInt))
    );
}

#[test]
fn apply_when_ref_then_same_reference_type_as_declared_reference() {
    let (library, context) = resolve("r := REF(n);");

    let id = concrete(first_assigned_type(&library));
    let types = context.types();

    let dint = types.id_of(&TypeName::from("DINT")).unwrap();
    assert_eq!(types.referenced_type(id), Some(dint));
    assert!(matches!(
        types.get_by_id(id).unwrap().representation,
        SemanticType::Reference { .. }
    ));
}

#[test]
fn apply_when_ref_and_reference_variable_then_one_type() {
    let (by_ref, _) = resolve("r := REF(n);");
    let (by_variable, _) = resolve("r := r;");

    assert_eq!(
        first_assigned_type(&by_ref),
        first_assigned_type(&by_variable)
    );
}

#[test]
fn apply_when_null_then_null() {
    let (library, _) = resolve("r := NULL;");

    assert_eq!(first_assigned_type(&library), Some(ExprType::Null));
}

#[test]
fn apply_when_deref_then_referenced_type() {
    let (library, context) = resolve("n := r^;");

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("DINT"))
    );
}

/// Resolves `body` inside a program over a structure, an array of it and a
/// reference to that array.
fn resolve_points(body: &str) -> (Library, SemanticContext) {
    let program = format!(
        "
TYPE
  POINT : STRUCT x : INT; y : INT; END_STRUCT;
END_TYPE
PROGRAM main
VAR
  n : INT;
  p : POINT;
  pts : ARRAY[1..2] OF POINT;
  rp : REF_TO ARRAY[1..2] OF POINT;
END_VAR
  {body}
END_PROGRAM
"
    );
    parse_and_resolve_types_with_options(
        &program,
        &CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
    )
}

#[test]
fn apply_when_array_element_then_element_type() {
    let (library, context) = resolve_points("p := pts[1];");

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("POINT"))
    );
}

#[test]
fn apply_when_dereferenced_array_element_then_element_type() {
    let (library, context) = resolve_points("p := rp^[1];");

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("POINT"))
    );
}

#[test]
fn apply_when_field_of_array_element_then_field_type() {
    let (library, context) = resolve_points("n := pts[1].x;");

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("INT"))
    );
}

/// Resolves `body` in a method of `FB_Motor`, which declares `count : INT`
/// and `EXTENDS` `FB_Base`, which declares `level : DINT`. The method
/// declares `count : LINT` as a parameter. `speed : BOOL` is a global.
fn resolve_in_method(body: &str) -> (Library, SemanticContext) {
    let program = format!(
        "
VAR_GLOBAL
  speed : BOOL;
END_VAR
FUNCTION_BLOCK FB_Base
VAR
  level : DINT;
  levels : ARRAY[1..3] OF DINT;
END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_Motor EXTENDS FB_Base
VAR
  count : INT;
  counts : ARRAY[1..3] OF INT;
END_VAR
METHOD Run
VAR_INPUT
  count : LINT;
END_VAR
VAR
  n : DINT;
END_VAR
  {body}
END_METHOD
END_FUNCTION_BLOCK
"
    );
    parse_and_resolve_types_with_options(
        &program,
        &CompilerOptions {
            allow_fb_inheritance: true,
            allow_this_pointer: true,
            allow_top_level_var_global: true,
            ..CompilerOptions::default()
        },
    )
}

/// Resolves `unit` after an enumeration `E_State` that has a value `Error`.
fn resolve_with_enumeration(unit: &str) -> (Library, SemanticContext) {
    let program = format!(
        "
TYPE E_State : (Idle, Error); END_TYPE
{unit}
"
    );
    parse_and_resolve_types_with_options(
        &program,
        &CompilerOptions {
            allow_fb_inheritance: true,
            allow_this_pointer: true,
            allow_top_level_var_global: true,
            ..CompilerOptions::default()
        },
    )
}

#[rstest::rstest]
#[case::own_field_hidden_by_parameter("THIS^.count", "INT")]
#[case::inherited_field("THIS^.level", "DINT")]
#[case::inherited_field_through_super("SUPER^.level", "DINT")]
#[case::array_element("THIS^.counts[1]", "INT")]
#[case::inherited_array_element("THIS^.levels[1]", "DINT")]
#[case::inherited_array_element_through_super("SUPER^.levels[1]", "DINT")]
fn apply_when_self_ref_member_then_declared_type_of_the_field(
    #[case] member: &str,
    #[case] expected: &str,
) {
    let (library, context) = resolve_in_method(&format!("n := {member};"));

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from(expected))
    );
}

#[rstest::rstest]
#[case::global_is_not_a_member_of_this("THIS^.speed")]
#[case::own_field_is_not_visible_through_super("SUPER^.count")]
fn apply_when_self_ref_names_no_member_then_no_type(#[case] member: &str) {
    let (library, _context) = resolve_in_method(&format!("n := {member};"));

    assert_eq!(None, first_assigned_type(&library));
}

/// A variable in scope hides an enumerated value of the same name, wherever
/// the variable is declared: these are the names the late-bound pass used to
/// take for the enumerated value because it knew only the enclosing unit's
/// own variables.
#[rstest::rstest]
#[case::method_input(
    "FUNCTION_BLOCK FB_A VAR b : BOOL; END_VAR METHOD M VAR_INPUT Error : BOOL; END_VAR b := Error; END_METHOD END_FUNCTION_BLOCK"
)]
#[case::method_local(
    "FUNCTION_BLOCK FB_A VAR b : BOOL; END_VAR METHOD M VAR Error : BOOL; END_VAR b := Error; END_METHOD END_FUNCTION_BLOCK"
)]
#[case::global(
    "VAR_GLOBAL Error : BOOL; END_VAR PROGRAM main VAR b : BOOL; END_VAR b := Error; END_PROGRAM"
)]
#[case::inherited_field(
    "FUNCTION_BLOCK FB_Base VAR Error : BOOL; END_VAR END_FUNCTION_BLOCK FUNCTION_BLOCK FB_A EXTENDS FB_Base VAR b : BOOL; END_VAR METHOD M b := Error; END_METHOD END_FUNCTION_BLOCK"
)]
#[case::property_set_input(
    "FUNCTION_BLOCK FB_A VAR b : BOOL; END_VAR PROPERTY Error : BOOL SET b := Error; END_SET END_PROPERTY END_FUNCTION_BLOCK"
)]
fn apply_when_variable_named_like_enumerated_value_in_scope_then_variable_type(#[case] unit: &str) {
    let (library, context) = resolve_with_enumeration(unit);

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("BOOL"))
    );
}

#[test]
fn apply_when_no_variable_named_like_enumerated_value_then_enumeration_type() {
    let (library, context) =
        resolve_with_enumeration("PROGRAM main VAR s : E_State; END_VAR s := Error; END_PROGRAM");

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("E_State"))
    );
}

fn literal(generic: GenericTypeName) -> Option<ExprType> {
    Some(ExprType::Literal(generic))
}

#[spec_test(REQ_ETR_analyzer_012)]
#[rstest]
#[case::decimal("n := 165;", GenericTypeName::UnsignedIntLiteral)]
#[case::based("n := 16#A5;", GenericTypeName::UnsignedIntLiteral)]
#[case::trunc("n := TRUNC(1.5);", GenericTypeName::AnyInt)]
#[case::bcd_to_int("n := BCD_TO_INT(16#12);", GenericTypeName::AnyInt)]
fn apply_when_untyped_integer_then_its_category(
    #[case] body: &str,
    #[case] expected: GenericTypeName,
) {
    let (library, _) = resolve(body);

    assert_eq!(first_assigned_type(&library), literal(expected));
}

#[spec_test(REQ_ETR_analyzer_013)]
#[rstest]
#[case::arithmetic("n := 16#0F + 1;")]
#[case::negation("n := -5;")]
#[case::numeric_function("n := ABS(5);")]
#[case::arithmetic_function("n := ADD(1, 2);")]
fn apply_when_numeric_operation_on_literals_then_any_int(#[case] body: &str) {
    let (library, _) = resolve(body);

    assert_eq!(
        first_assigned_type(&library),
        literal(GenericTypeName::AnyInt)
    );
}

#[spec_test(REQ_ETR_analyzer_018)]
#[test]
fn apply_when_unary_plus_of_variable_then_operand_type() {
    let options = CompilerOptions {
        allow_unary_plus: true,
        ..CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3)
    };
    let (library, context) = resolve_with("n := +n;", &options);

    assert_eq!(
        Some(concrete(first_assigned_type(&library))),
        context.types().id_of(&TypeName::from("DINT"))
    );
}

#[spec_test(REQ_ETR_analyzer_014)]
#[rstest]
#[case::bitwise("n := 16#0F AND 16#F0;")]
#[case::not("n := NOT 16#0F;")]
#[case::bitwise_function("n := XOR(1, 2);")]
#[case::shift("n := SHL(16#0001, 2);")]
fn apply_when_bitwise_operation_on_literals_then_untyped_bit_string(#[case] body: &str) {
    let (library, _) = resolve(body);

    assert_eq!(
        first_assigned_type(&library),
        literal(GenericTypeName::UntypedBitString)
    );
}

#[spec_test(REQ_ETR_analyzer_014)]
#[rstest]
#[case::bitwise("n := 16#0F AND 16#F0;")]
#[case::not("n := NOT 16#0F;")]
#[case::bitwise_function("n := XOR(1, 2);")]
#[case::shift("n := SHL(16#0001, 2);")]
fn apply_when_bitwise_operation_on_literals_with_untyped_int_flag_then_any_int(#[case] body: &str) {
    let options = CompilerOptions {
        allow_untyped_int_to_bit_string: true,
        ..CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3)
    };
    let (library, _) = resolve_with(body, &options);

    assert_eq!(
        first_assigned_type(&library),
        literal(GenericTypeName::AnyInt)
    );
}

#[spec_test(REQ_ETR_analyzer_015)]
#[rstest]
#[case::max("n := MAX(1, 2);")]
#[case::sel("n := SEL(TRUE, 1, 2);")]
#[case::parentheses("n := (16#A5);")]
fn apply_when_selection_of_literals_then_unsigned_int_literal(#[case] body: &str) {
    let (library, _) = resolve(body);

    assert_eq!(
        first_assigned_type(&library),
        literal(GenericTypeName::UnsignedIntLiteral)
    );
}

/// A method whose result is a reference spelled in place gives its call that
/// reference type, as a function whose result is one does.
#[spec_test(REQ_IC_analyzer_158)]
#[rstest]
#[case::method("p := k.M();")]
#[case::function("p := F();")]
fn apply_when_call_result_is_reference_spelled_in_place_then_that_reference(#[case] body: &str) {
    let program = format!(
        "
PROGRAM main
VAR
  k : Block;
  p : POINTER TO INT;
END_VAR
  {body}
END_PROGRAM
FUNCTION F : POINTER TO INT
  RETURN;
END_FUNCTION
FUNCTION_BLOCK Block
METHOD M : POINTER TO INT
  RETURN;
END_METHOD
END_FUNCTION_BLOCK
"
    );
    let (library, context) = parse_and_resolve_types_with_options(
        &program,
        &CompilerOptions::from_dialect(Dialect::Codesys),
    );

    let types = context.types();
    assert_eq!(
        types.referenced_type(concrete(first_assigned_type(&library))),
        types.id_of(&TypeName::from("INT"))
    );
}
