//! Tests of what a bare identifier, a dotted name and a call written with a
//! library prefix become.

use std::convert::Infallible;

use ironplc_dsl::common::*;
use ironplc_dsl::textual::*;
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::test_helpers::{configuration_with_globals, parse_and_resolve_types_with_options};

/// What a bare identifier became.
#[derive(Debug, PartialEq)]
enum Became {
    EnumeratedValue,
    Variable,
    /// A variable read through its reference (`REFERENCE TO`).
    Dereferenced,
    /// A variable whose address is taken (`ADR(x)`).
    Referenced,
    /// A structure initializer value that reads a variable.
    InitializerExpression,
    /// A structure initializer value that is an enumerated value.
    InitializerEnumeratedValue,
}

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_top_level_var_global: true,
        allow_reference_to: true,
        allow_adr: true,
        allow_pointer_to: true,
        allow_struct_initializer_expressions: true,
        ..CompilerOptions::default()
    }
}

/// What the value of each assignment and each structure initializer
/// element of `program` became, in source order.
fn became(program: &str) -> Vec<Became> {
    became_with(program, &options())
}

/// As [`became`], resolving `program` under `options`.
fn became_with(program: &str, options: &CompilerOptions) -> Vec<Became> {
    struct Collect(Vec<Became>);
    impl Visitor<Infallible> for Collect {
        type Value = ();
        fn visit_assignment(&mut self, node: &Assignment) -> Result<(), Infallible> {
            self.0.push(match &node.value.kind {
                ExprKind::EnumeratedValue(_) => Became::EnumeratedValue,
                ExprKind::Variable(_) => Became::Variable,
                ExprKind::Deref(inner) if matches!(inner.kind, ExprKind::Variable(_)) => {
                    Became::Dereferenced
                }
                ExprKind::Ref(_) => Became::Referenced,
                other => panic!("unexpected value {other:?}"),
            });
            Ok(())
        }
        fn visit_struct_initial_value_assignment_kind(
            &mut self,
            node: &StructInitialValueAssignmentKind,
        ) -> Result<(), Infallible> {
            match node {
                StructInitialValueAssignmentKind::Expression(_) => {
                    self.0.push(Became::InitializerExpression)
                }
                StructInitialValueAssignmentKind::EnumeratedValue(_) => {
                    self.0.push(Became::InitializerEnumeratedValue)
                }
                _ => {}
            }
            Ok(())
        }
    }
    let (library, _) = parse_and_resolve_types_with_options(program, options);
    let mut collect = Collect(vec![]);
    let _ = collect.walk(&library);
    collect.0
}

#[rstest]
#[case::inline_enumeration(
    "FUNCTION_BLOCK FB VAR Color : (Red, Green, Blue); END_VAR Color := Green; END_FUNCTION_BLOCK"
)]
#[case::named_enumeration(
    "TYPE Colors : (Red, Green); END_TYPE
     FUNCTION_BLOCK FB VAR Color : Colors; END_VAR Color := Green; END_FUNCTION_BLOCK"
)]
#[case::enumeration_with_initial_value(
    "TYPE Colors : (Red, Green); END_TYPE
     FUNCTION_BLOCK FB VAR Color : Colors := Red; END_VAR Color := Green; END_FUNCTION_BLOCK"
)]
#[case::inline_enumeration_in_a_method(
    "FUNCTION_BLOCK FB METHOD M VAR t : (T0, T1) := T1; END_VAR t := T0; END_METHOD END_FUNCTION_BLOCK"
)]
// `ON` is a keyword that the parser also accepts as a name.
// See https://github.com/ironplc/ironplc/issues/1944.
#[case::keyword_named_member(
    "TYPE M : (Off, On); END_TYPE
     FUNCTION_BLOCK FB VAR c : M; END_VAR c := On; END_FUNCTION_BLOCK"
)]
fn apply_when_no_variable_has_the_name_then_enumerated_value(#[case] program: &str) {
    assert_eq!(vec![Became::EnumeratedValue], became(program));
}

/// A variable in scope hides an enumerated value of the same name,
/// wherever the variable is declared.
#[rstest]
#[case::own_variable(
    "FUNCTION_BLOCK FB VAR b : BOOL; Error : BOOL; END_VAR b := Error; END_FUNCTION_BLOCK"
)]
#[case::method_input(
    "FUNCTION_BLOCK FB VAR b : BOOL; END_VAR METHOD M VAR_INPUT Error : BOOL; END_VAR b := Error; END_METHOD END_FUNCTION_BLOCK"
)]
#[case::method_local(
    "FUNCTION_BLOCK FB VAR b : BOOL; END_VAR METHOD M VAR Error : BOOL; END_VAR b := Error; END_METHOD END_FUNCTION_BLOCK"
)]
#[case::global(
    "VAR_GLOBAL Error : BOOL; END_VAR
     PROGRAM main VAR b : BOOL; END_VAR b := Error; END_PROGRAM"
)]
#[case::inherited_field(
    "FUNCTION_BLOCK FB_Base VAR Error : BOOL; END_VAR END_FUNCTION_BLOCK
     FUNCTION_BLOCK FB EXTENDS FB_Base VAR b : BOOL; END_VAR METHOD M b := Error; END_METHOD END_FUNCTION_BLOCK"
)]
#[case::property_set_input(
    "FUNCTION_BLOCK FB VAR b : BOOL; END_VAR PROPERTY Error : BOOL SET b := Error; END_SET END_PROPERTY END_FUNCTION_BLOCK"
)]
#[case::function_input(
    "FUNCTION F : BOOL VAR_INPUT Error : BOOL; END_VAR F := Error; END_FUNCTION"
)]
fn apply_when_a_variable_has_the_name_then_variable(#[case] program: &str) {
    // The enumeration is declared in front of every program.
    let program = format!("TYPE E_State : (Idle, Error); END_TYPE\n{program}");
    assert_eq!(vec![Became::Variable], became(&program));
}

/// Without top-level globals a body reaches a global only through a
/// `VAR_EXTERNAL`, so a global it does not reach hides no enumerated
/// value.
#[rstest]
#[case::not_reached("", Became::EnumeratedValue)]
#[case::reached_through_external("VAR_EXTERNAL Error : BOOL; END_VAR", Became::Variable)]
fn apply_when_strict_global_has_the_name_then_variable_only_through_external(
    #[case] external: &str,
    #[case] expected: Became,
) {
    let program = format!(
        "TYPE E_State : (Idle, Error); END_TYPE
         {}
         PROGRAM main {external} VAR b : BOOL; END_VAR b := Error; END_PROGRAM",
        configuration_with_globals("Error : BOOL;")
    );
    assert_eq!(
        vec![expected],
        became_with(&program, &CompilerOptions::default())
    );
}

/// The target being an enumeration does not make the name an enumerated
/// value: the variable in scope still wins.
#[test]
fn apply_when_target_is_enumeration_and_variable_has_the_name_then_variable() {
    let program = "
TYPE E_State : (Idle, Error); END_TYPE
FUNCTION_BLOCK FB
VAR
s : E_State;
Error : E_State;
END_VAR
s := Error;
END_FUNCTION_BLOCK";
    assert_eq!(vec![Became::Variable], became(program));
}

#[test]
fn apply_when_name_is_neither_variable_nor_enumerated_value_then_variable() {
    let program = "
FUNCTION_BLOCK FB
VAR
b : BOOL;
END_VAR
b := Undeclared;
END_FUNCTION_BLOCK";
    assert_eq!(vec![Became::Variable], became(program));
}

#[rstest]
#[case::global(
    "VAR_GLOBAL Error : E_State; END_VAR
     PROGRAM main VAR s : S := (x := Error); END_VAR END_PROGRAM",
    Became::InitializerExpression
)]
#[case::method_variable(
    "FUNCTION_BLOCK FB METHOD M VAR Error : E_State; s : S := (x := Error); END_VAR END_METHOD END_FUNCTION_BLOCK",
    Became::InitializerExpression
)]
#[case::enumerated_value(
    "PROGRAM main VAR s : S := (x := Error); END_VAR END_PROGRAM",
    Became::InitializerEnumeratedValue
)]
fn apply_when_structure_initializer_names_something_then_decided_like_any_name(
    #[case] program: &str,
    #[case] expected: Became,
) {
    let program = format!(
        "TYPE E_State : (Idle, Error); END_TYPE
         TYPE S : STRUCT x : E_State; END_STRUCT; END_TYPE
         {program}"
    );
    assert_eq!(vec![expected], became(&program));
}

/// `program`, after the types the dotted-name tests use.
fn with_dotted_types(program: &str) -> String {
    format!(
        "TYPE E_State : (Idle, Error); END_TYPE
         TYPE E_Alias : E_State; END_TYPE
         TYPE S : STRUCT x : E_State; END_STRUCT; END_TYPE
         TYPE S2 : STRUCT Error : E_State; END_STRUCT; END_TYPE
         TYPE S3 : STRUCT E_State : S2; END_STRUCT; END_TYPE
         {program}"
    )
}

/// `Type.value` and `Lib.Type.value` name an enumerated value when no
/// variable in scope has the first name and `Type` is an enumeration.
#[rstest]
#[case::assignment(
    "PROGRAM main VAR c : E_State; END_VAR c := E_State.Error; END_PROGRAM",
    Became::EnumeratedValue
)]
#[case::alias(
    "PROGRAM main VAR c : E_State; END_VAR c := E_Alias.Error; END_PROGRAM",
    Became::EnumeratedValue
)]
#[case::library_prefix(
    "PROGRAM main VAR c : E_State; END_VAR c := Lib.E_State.Error; END_PROGRAM",
    Became::EnumeratedValue
)]
#[case::structure_initializer(
    "PROGRAM main VAR s : S := (x := E_State.Error); END_VAR END_PROGRAM",
    Became::InitializerEnumeratedValue
)]
// A variable in scope wins, even when the name after it is an
// enumeration.
#[case::first_name_is_a_variable(
    "PROGRAM main VAR c : E_State; E_State : S2; END_VAR c := E_State.Error; END_PROGRAM",
    Became::Variable
)]
#[case::first_name_of_three_is_a_variable(
    "PROGRAM main VAR c : E_State; r : S3; END_VAR c := r.E_State.Error; END_PROGRAM",
    Became::Variable
)]
#[case::structure_initializer_reads_a_variable(
    "PROGRAM main VAR E_State : S2; s : S := (x := E_State.Error); END_VAR END_PROGRAM",
    Became::InitializerExpression
)]
#[case::not_an_enumeration(
    "PROGRAM main VAR c : E_State; END_VAR c := S.x; END_PROGRAM",
    Became::Variable
)]
#[case::undeclared(
    "PROGRAM main VAR c : E_State; END_VAR c := Nope.Error; END_PROGRAM",
    Became::Variable
)]
fn apply_when_dotted_name_then_enumerated_value_only_for_enumeration_not_in_scope(
    #[case] program: &str,
    #[case] expected: Became,
) {
    assert_eq!(vec![expected], became(&with_dotted_types(program)));
}

/// Implicit dereference and `ADR` need bare names to already be
/// variables, so a variable named like an enumerated value must be one
/// before they run.
#[test]
fn apply_when_reference_to_variable_has_the_name_then_read_through_the_reference() {
    let program = "
TYPE E_State : (Idle, Error); END_TYPE
PROGRAM main
VAR
b : BOOL;
target : BOOL;
Error : REFERENCE TO BOOL;
END_VAR
Error REF= target;
b := Error;
END_PROGRAM";
    // `Error REF= target` binds the reference, then `b := Error` reads
    // through it.
    assert_eq!(
        vec![Became::Referenced, Became::Dereferenced],
        became(program)
    );
}

#[test]
fn apply_when_method_reference_to_variable_has_the_name_then_read_through_the_reference() {
    let program = "
TYPE E_State : (Idle, Error); END_TYPE
FUNCTION_BLOCK FB
VAR
b : BOOL;
END_VAR
METHOD M
VAR
target : BOOL;
Error : REFERENCE TO BOOL;
END_VAR
Error REF= target;
b := Error;
END_METHOD
END_FUNCTION_BLOCK";
    assert!(became(program).contains(&Became::Dereferenced));
}

#[test]
fn apply_when_adr_operand_has_the_name_then_address_of_the_variable() {
    let program = "
TYPE E_State : (Idle, Error); END_TYPE
FUNCTION_BLOCK FB
VAR
p : POINTER TO BOOL;
END_VAR
METHOD M
VAR
Error : BOOL;
END_VAR
p := ADR(Error);
END_METHOD
END_FUNCTION_BLOCK";
    assert_eq!(vec![Became::Referenced], became(program));
}

#[test]
fn collect_enum_values_when_inline_enum_in_method_then_collects_members() {
    let program = "
FUNCTION_BLOCK FB_TEST
METHOD M1 : DINT
    VAR
        t : (T0, T1) := T1;
    END_VAR
    IF t = T1 THEN
        M1 := 1;
    END_IF;
END_METHOD
END_FUNCTION_BLOCK";
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };
    let library =
        ironplc_parser::parse_program(program, &ironplc_dsl::core::FileId::default(), &options)
            .unwrap();
    let values = super::collect_enum_values(&library);
    assert!(values.contains(&ironplc_dsl::core::Id::from("T0")));
    assert!(values.contains(&ironplc_dsl::core::Id::from("T1")));
}

/// Each call in `program`, in source order: `Lib.F` for a call of the
/// function `F` written with the prefix `Lib`, `F` for one without, and
/// `method` for a method call.
fn calls(program: &str) -> Vec<String> {
    struct Collect(Vec<String>);
    impl Visitor<Infallible> for Collect {
        type Value = ();
        fn visit_expr_kind(&mut self, node: &ExprKind) -> Result<(), Infallible> {
            match node {
                ExprKind::Function(f) => self.0.push(match &f.qualifier {
                    Some(prefix) => format!("{prefix}.{}", f.name),
                    None => f.name.to_string(),
                }),
                ExprKind::MethodCall(_) => self.0.push("method".to_string()),
                _ => {}
            }
            node.recurse_visit(self)
        }
    }
    let (library, _) = parse_and_resolve_types_with_options(program, &options());
    let mut collect = Collect(Vec::new());
    let _ = collect.walk(&library);
    collect.0
}

/// The declarations the call tests use: a function `F` and a function
/// block whose method is also named `F`.
const CALLEES: &str = "
FUNCTION F : LREAL
VAR_INPUT a : LREAL; END_VAR
F := a;
END_FUNCTION
FUNCTION_BLOCK FB_Calc
METHOD F : LREAL
VAR_INPUT a : LREAL; END_VAR
F := a;
END_METHOD
END_FUNCTION_BLOCK";

/// `Lib.F(args)` is a call of the function `F` only when nothing in scope
/// declares `Lib`, following TwinCAT's search order for the first name:
/// variables, then function block, type and program names, then library
/// namespaces.
#[rstest]
#[case::library_prefix("x := Lib.F(1.0);", "", &["Lib.F"])]
#[case::named_argument("x := Lib.F(a := 1.0);", "", &["Lib.F"])]
#[case::argument_of_a_call("x := F(Lib.F(1.0));", "", &["F", "Lib.F"])]
#[case::argument_of_a_prefixed_call("x := Lib.F(Lib.F(1.0));", "", &["Lib.F", "Lib.F"])]
#[case::operand("x := 1.0 + Lib.F(1.0);", "", &["Lib.F"])]
#[case::variable_in_scope("x := Lib.F(1.0);", "Lib : FB_Calc;", &["method"])]
#[case::function_block_type_name("x := FB_Calc.F(1.0);", "", &["method"])]
#[case::program_name("x := main.F(1.0);", "", &["method"])]
#[case::not_a_function("x := Lib.G(1.0);", "", &["method"])]
fn apply_when_dotted_call_then_function_call_only_when_prefix_not_in_scope(
    #[case] body: &str,
    #[case] variables: &str,
    #[case] expected: &[&str],
) {
    let program =
        format!("{CALLEES}\nPROGRAM main VAR x : LREAL; {variables} END_VAR {body} END_PROGRAM");
    assert_eq!(calls(&program), expected);
}
