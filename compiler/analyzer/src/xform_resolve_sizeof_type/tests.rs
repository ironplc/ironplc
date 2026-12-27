//! Tests of which `SIZEOF` the pass resolves and what the rest of the
//! analysis then reports in each position one is written: an array's bound,
//! an initializer and a statement. `type_sizes` tests the sizes.

use super::*;
use crate::stages::analyze;
use crate::test_helpers::{codes, NOT_SUPPORTED_CODE};
use ironplc_dsl::core::FileId;
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::Dialect;
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use rstest::rstest;

const TYPES: &str = "
TYPE ST_Rec : STRUCT a : DWORD; b : WORD; c : WORD; END_STRUCT; END_TYPE
TYPE ST_Odd : STRUCT a : BYTE; w : WSTRING[1]; END_STRUCT; END_TYPE
TYPE Hidden : STRUCT a : DWORD; END_STRUCT; END_TYPE
";

const VARIABLES: &str = "VAR n : UDINT; local : DINT; Hidden : LINT; END_VAR";

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

fn without_sizeof() -> CompilerOptions {
    CompilerOptions {
        allow_sizeof: false,
        ..twincat()
    }
}

/// A block with `value` as the bound of an array.
fn in_bound(value: &str) -> String {
    format!(
        "{TYPES} FUNCTION_BLOCK fb {VARIABLES}
         VAR a : ARRAY[0..{value}] OF BYTE; END_VAR
         END_FUNCTION_BLOCK"
    )
}

/// A block with `value` as the initial value of a constant.
fn in_initializer(value: &str) -> String {
    format!(
        "{TYPES} FUNCTION_BLOCK fb {VARIABLES}
         VAR CONSTANT K : UDINT := {value}; END_VAR
         END_FUNCTION_BLOCK"
    )
}

/// A block with `value` assigned in a statement.
fn in_statement(value: &str) -> String {
    format!("{TYPES} FUNCTION_BLOCK fb {VARIABLES} n := {value}; END_FUNCTION_BLOCK")
}

fn parse(source: &str, options: &CompilerOptions) -> Library {
    parse_program(source, &FileId::default(), options).unwrap()
}

/// The problem codes that every pass and rule report for `source`, so that a
/// second report of the same `SIZEOF` shows up.
fn analyzed_codes(source: &str, options: &CompilerOptions) -> Vec<String> {
    let (_, context) = analyze(&[&parse(source, options)], options).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect()
}

/// The names that an expression of the program writes as a type's.
struct TypeNames(Vec<String>);

impl Visitor<Infallible> for TypeNames {
    type Value = ();

    fn visit_expr(&mut self, node: &Expr) -> Result<(), Infallible> {
        if let ExprKind::TypeName(type_name) = &node.kind {
            self.0.push(type_name.to_string());
        }
        node.recurse_visit(self)
    }
}

/// The types that a statement of `source` names as the operand of `SIZEOF`
/// after the pass, which reports nothing.
fn sized_types(source: &str) -> Vec<String> {
    let options = twincat();
    let (library, _, diagnostics) = apply(parse(source, &options), &options);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");

    let mut names = TypeNames(vec![]);
    let Ok(()) = names.walk(&library);
    names.0
}

#[rstest]
#[case::declared_type("SIZEOF(ST_Rec)", &["ST_Rec"])]
#[case::elementary_type("SIZEOF(LREAL)", &["LREAL"])]
#[case::lower_case("sizeof(st_rec)", &["st_rec"])]
#[case::argument_of_other_call("ABS(SIZEOF(ST_Rec) + SIZEOF(INT))", &["ST_Rec", "INT"])]
#[case::variable("SIZEOF(local)", &[])]
#[case::variable_that_hides_a_type("SIZEOF(Hidden)", &[])]
#[case::undeclared_name("SIZEOF(ST_Missing)", &[])]
#[case::expression("SIZEOF(local + 1)", &[])]
#[case::two_operands("SIZEOF(ST_Rec, ST_Rec)", &[])]
#[case::library_prefix("Lib.SIZEOF(ST_Rec)", &[])]
#[case::other_function("ABS(ST_Rec)", &[])]
fn apply_when_statement_then_operand_is_type_only_for_sizeof_of_type(
    #[case] value: &str,
    #[case] expected: &[&str],
) {
    assert_eq!(sized_types(&in_statement(value)), expected);
}

#[rstest]
fn analyze_when_sizeof_of_type_then_no_problem(
    #[values(in_bound, in_initializer, in_statement)] position: fn(&str) -> String,
    #[values("SIZEOF(ST_Rec)", "2 * (SIZEOF(ST_Rec) + 4) - 1", "SIZEOF(LREAL)")] value: &str,
) {
    assert!(analyzed_codes(&position(value), &twincat()).is_empty());
}

/// A literal would be accepted by a `BOOL` and by an enumeration, and its
/// negation refused by a `UDINT`.
#[rstest]
#[case::bool("flag := {}", &[Problem::FunctionCallReturnTypeMismatch])]
#[case::enumeration("color := {}", &[Problem::FunctionCallReturnTypeMismatch])]
#[case::negated("n := -{}", &[])]
fn analyze_when_sizeof_in_statement_then_as_strict_as_of_a_variable(
    #[case] statement: &str,
    #[case] expected: &[Problem],
    #[values("SIZEOF(ST_Rec)", "SIZEOF(BOOL)", "SIZEOF(flag)")] value: &str,
) {
    let source = format!(
        "{TYPES} TYPE Color : (RED, GREEN); END_TYPE
         PROGRAM main VAR flag : BOOL; color : Color; n : UDINT; END_VAR {};
         END_PROGRAM",
        statement.replace("{}", value)
    );

    assert_eq!(analyzed_codes(&source, &twincat()), codes(expected));
}

/// `Outer` has a size once `Inner` has, and that once `ST_Rec` has, whichever
/// is declared first.
#[test]
fn apply_when_bound_of_type_uses_sizeof_then_type_has_size() {
    let source = "
TYPE Outer : ARRAY[1..2 * SIZEOF(Inner)] OF BYTE; END_TYPE
TYPE Inner : ARRAY[1..SIZEOF(ST_Rec)] OF WORD; END_TYPE
TYPE ST_Rec : STRUCT a : DWORD; END_STRUCT; END_TYPE";
    let options = twincat();

    let (_, sizes, diagnostics) = apply(parse(source, &options), &options);

    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(sizes.size_of(&TypeName::from("Inner")), Ok(8));
    assert_eq!(sizes.size_of(&TypeName::from("Outer")), Ok(16));
}

/// A type that takes its size from itself has none, in each place it is
/// asked for.
#[test]
fn apply_when_types_take_size_from_each_other_then_not_supported() {
    let source = "
TYPE A : ARRAY[1..SIZEOF(B)] OF BYTE; END_TYPE
TYPE B : ARRAY[1..SIZEOF(A)] OF BYTE; END_TYPE";
    let options = twincat();

    let (_, _, diagnostics) = apply(parse(source, &options), &options);

    let reported: Vec<_> = diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(reported, [NOT_SUPPORTED_CODE; 2]);
}

#[rstest]
fn analyze_when_sizeof_of_unsized_structure_then_only_not_supported(
    #[values(in_bound, in_initializer, in_statement)] position: fn(&str) -> String,
) {
    assert_eq!(
        analyzed_codes(&position("SIZEOF(ST_Odd) - 1"), &twincat()),
        [NOT_SUPPORTED_CODE]
    );
}

/// The size of a variable is no constant, also where a type has its name.
#[rstest]
#[case::bound(in_bound, &[Problem::ArrayBoundNotConstantExpression])]
#[case::initializer(
    in_initializer,
    &[Problem::InitializerNotConstantExpression, Problem::ConstantMustHaveInitializer]
)]
#[case::statement(in_statement, &[])]
fn analyze_when_sizeof_of_variable_then_problem_only_where_constant_is_needed(
    #[case] position: fn(&str) -> String,
    #[case] expected: &[Problem],
    #[values("SIZEOF(local)", "SIZEOF(Hidden)")] value: &str,
) {
    assert_eq!(
        analyzed_codes(&position(value), &twincat()),
        codes(expected)
    );
}

#[rstest]
#[case::bound(
    in_bound,
    &[Problem::ArrayBoundNotConstantExpression, Problem::FunctionCallUndeclared]
)]
#[case::initializer(
    in_initializer,
    &[Problem::InitializerNotConstantExpression, Problem::ConstantMustHaveInitializer]
)]
#[case::statement(in_statement, &[Problem::FunctionCallUndeclared])]
fn analyze_when_sizeof_disabled_then_not_resolved(
    #[case] position: fn(&str) -> String,
    #[case] expected: &[Problem],
) {
    assert_eq!(
        analyzed_codes(&position("SIZEOF(LREAL)"), &without_sizeof()),
        codes(expected)
    );
}

/// The literal the size becomes does not turn a bound or an initializer into
/// one that needs no flag of its own.
#[rstest]
#[case::bound(in_bound, &[Problem::ConstantTypeParamNotAllowed])]
#[case::initializer(in_initializer, &[Problem::ConstantInitializerExpressionNotAllowed])]
#[case::statement(in_statement, &[])]
fn analyze_when_only_sizeof_enabled_then_position_needs_its_own_flag(
    #[case] position: fn(&str) -> String,
    #[case] expected: &[Problem],
) {
    let options = CompilerOptions {
        allow_sizeof: true,
        ..CompilerOptions::default()
    };

    assert_eq!(
        analyzed_codes(&position("SIZEOF(ST_Rec)"), &options),
        codes(expected)
    );
}

/// `Rec` is a type, and `base` and some scopes declare a variable of its name.
#[rstest]
#[case::own_variable(
    "FUNCTION_BLOCK fb VAR rec : LINT; END_VAR n := SIZEOF(Rec); END_FUNCTION_BLOCK",
    &[]
)]
#[case::variable_of_enclosing_block(
    "FUNCTION_BLOCK fb VAR Rec : LINT; END_VAR
     METHOD m n := SIZEOF(Rec); END_METHOD END_FUNCTION_BLOCK",
    &[]
)]
#[case::inherited_variable(
    "FUNCTION_BLOCK fb EXTENDS base n := SIZEOF(Rec); END_FUNCTION_BLOCK",
    &[]
)]
#[case::method_variable(
    "FUNCTION_BLOCK fb
     METHOD m VAR Rec : LINT; END_VAR n := SIZEOF(Rec); END_METHOD END_FUNCTION_BLOCK",
    &[]
)]
#[case::variable_of_method_not_in_block(
    "FUNCTION_BLOCK fb METHOD m VAR Rec : LINT; END_VAR END_METHOD
     n := SIZEOF(Rec); END_FUNCTION_BLOCK",
    &["Rec"]
)]
#[case::no_such_variable("FUNCTION_BLOCK fb n := SIZEOF(Rec); END_FUNCTION_BLOCK", &["Rec"])]
fn apply_when_variable_has_name_of_type_then_type_only_where_variable_not_in_scope(
    #[case] block: &str,
    #[case] expected: &[&str],
) {
    let source = format!(
        "TYPE Rec : STRUCT a : DWORD; END_STRUCT; END_TYPE
         FUNCTION_BLOCK base VAR Rec : LINT; END_VAR END_FUNCTION_BLOCK {block}"
    );

    assert_eq!(sized_types(&source), expected);
}
