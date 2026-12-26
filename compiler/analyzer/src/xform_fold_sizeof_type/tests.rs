//! Tests of which `SIZEOF` the pass replaces and what the rest of the
//! analysis then reports in each position one is written: an array's bound,
//! an initializer and a statement. `declared_size` tests the sizes.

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
TYPE ST_Pad : STRUCT a : DWORD; b : BYTE; END_STRUCT; END_TYPE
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

/// What each assignment statement assigns.
struct Assigned(Vec<String>);

impl Visitor<Infallible> for Assigned {
    type Value = ();

    fn visit_assignment(&mut self, node: &Assignment) -> Result<(), Infallible> {
        self.0.push(node.value.to_string());
        Ok(())
    }
}

/// What each assignment statement of `source` assigns after the pass, which
/// reports nothing.
fn assigned_after_pass(source: &str) -> Vec<String> {
    let options = twincat();
    let (library, diagnostics) = apply(parse(source, &options), &options).unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");

    let mut assigned = Assigned(vec![]);
    let Ok(()) = assigned.walk(&library);
    assigned.0
}

#[rstest]
#[case::declared_type("SIZEOF(ST_Rec)", "8")]
#[case::elementary_type("SIZEOF(LREAL)", "8")]
#[case::lower_case("sizeof(st_rec)", "8")]
#[case::argument_of_other_call("ABS(SIZEOF(ST_Rec))", "ABS(8)")]
#[case::variable("SIZEOF(local)", "SIZEOF(local)")]
#[case::variable_that_hides_a_type("SIZEOF(Hidden)", "SIZEOF(Hidden)")]
#[case::undeclared_name("SIZEOF(ST_Missing)", "SIZEOF(ST_Missing)")]
#[case::two_operands("SIZEOF(ST_Rec, ST_Rec)", "SIZEOF(ST_Rec, ST_Rec)")]
#[case::other_function("ABS(ST_Rec)", "ABS(ST_Rec)")]
fn apply_when_statement_then_only_sizeof_of_type_is_its_size(
    #[case] value: &str,
    #[case] expected: &str,
) {
    assert_eq!(assigned_after_pass(&in_statement(value)), [expected]);
}

#[rstest]
fn analyze_when_sizeof_of_type_then_no_problem(
    #[values(in_bound, in_initializer, in_statement)] position: fn(&str) -> String,
    #[values("SIZEOF(ST_Rec)", "2 * (SIZEOF(ST_Rec) + 4) - 1", "SIZEOF(LREAL)")] value: &str,
) {
    assert!(analyzed_codes(&position(value), &twincat()).is_empty());
}

#[rstest]
fn analyze_when_sizeof_of_padded_structure_then_only_not_supported(
    #[values(in_bound, in_initializer, in_statement)] position: fn(&str) -> String,
) {
    assert_eq!(
        analyzed_codes(&position("SIZEOF(ST_Pad) - 1"), &twincat()),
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
fn analyze_when_sizeof_disabled_then_not_replaced(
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
    "SIZEOF(Rec)"
)]
#[case::variable_of_enclosing_block(
    "FUNCTION_BLOCK fb VAR Rec : LINT; END_VAR
     METHOD m n := SIZEOF(Rec); END_METHOD END_FUNCTION_BLOCK",
    "SIZEOF(Rec)"
)]
#[case::inherited_variable(
    "FUNCTION_BLOCK fb EXTENDS base n := SIZEOF(Rec); END_FUNCTION_BLOCK",
    "SIZEOF(Rec)"
)]
#[case::method_variable(
    "FUNCTION_BLOCK fb
     METHOD m VAR Rec : LINT; END_VAR n := SIZEOF(Rec); END_METHOD END_FUNCTION_BLOCK",
    "SIZEOF(Rec)"
)]
#[case::variable_of_method_not_in_block(
    "FUNCTION_BLOCK fb METHOD m VAR Rec : LINT; END_VAR END_METHOD
     n := SIZEOF(Rec); END_FUNCTION_BLOCK",
    "4"
)]
#[case::no_such_variable("FUNCTION_BLOCK fb n := SIZEOF(Rec); END_FUNCTION_BLOCK", "4")]
fn apply_when_variable_has_name_of_type_then_type_only_where_variable_not_in_scope(
    #[case] block: &str,
    #[case] expected: &str,
) {
    let source = format!(
        "TYPE Rec : STRUCT a : DWORD; END_STRUCT; END_TYPE
         FUNCTION_BLOCK base VAR Rec : LINT; END_VAR END_FUNCTION_BLOCK {block}"
    );

    assert_eq!(assigned_after_pass(&source), [expected]);
}
