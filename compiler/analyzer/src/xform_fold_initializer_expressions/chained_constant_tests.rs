//! Tests of a constant initialized by a constant expression that another
//! initializer names (`s : LREAL := d2r/3600.0;` after
//! `d2r : LREAL := PI/180.0;`): the constants of a scope are folded in
//! declaration order, so a chain reduces when each link is declared before
//! the constant that names it.
use super::tests::find_var_decl;
use super::*;
use crate::stages::{analyze, resolve_types};
use crate::test_helpers::{codes, global_variable_list};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_test::cast;

fn opts() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// A function block whose `VAR CONSTANT` block declares `constants`.
fn function_block(constants: &str) -> String {
    format!(
        "
FUNCTION_BLOCK fb
VAR CONSTANT
    {constants}
END_VAR
END_FUNCTION_BLOCK"
    )
}

/// The library after type resolution of `libraries`, where the fold runs,
/// and the problem codes it reports.
fn resolved(libraries: &[&Library], options: &CompilerOptions) -> (Library, Vec<String>) {
    let (library, context) = resolve_types(libraries, options).unwrap();
    let codes = context
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect();
    (library, codes)
}

fn parse(source: &str, options: &CompilerOptions) -> Library {
    parse_program(source, &FileId::default(), options).unwrap()
}

/// The problem codes `analyze` reports for `source`, in order.
fn analyzed_codes(source: &str, options: &CompilerOptions) -> Vec<String> {
    let (_, context) = analyze(&[&parse(source, options)], options).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect()
}

/// The initial value of the declaration `name` after the fold.
fn value(library: &Library, name: &str) -> ConstantKind {
    let simple = cast!(
        &find_var_decl(library, name).initializer,
        InitialValueAssignmentKind::Simple
    );
    simple.initial_value.clone().unwrap()
}

fn integer_value(library: &Library, name: &str) -> u128 {
    cast!(value(library, name), ConstantKind::IntegerLiteral)
        .value
        .value
        .value
}

fn real_value(library: &Library, name: &str) -> f64 {
    cast!(value(library, name), ConstantKind::RealLiteral).value
}

#[test]
fn apply_when_local_constant_names_earlier_expression_constant_then_folds() {
    let source = function_block("d2r : LREAL := 3.0/180.0;\n    s : LREAL := d2r/3600.0;");

    let (library, codes) = resolved(&[&parse(&source, &opts())], &opts());

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(3.0 / 180.0 / 3600.0, real_value(&library, "s"));
}

#[test]
fn apply_when_chain_of_three_local_constants_then_each_folds() {
    let source = function_block("A : INT := 1 + 1;\n    B : INT := A * 3;\n    C : INT := B + A;");

    let (library, codes) = resolved(&[&parse(&source, &opts())], &opts());

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(8, integer_value(&library, "C"));
}

#[test]
fn apply_when_global_constant_names_earlier_expression_constant_then_folds() {
    let source = "
VAR_GLOBAL CONSTANT
    G1 : INT := 2 * 3;
    G2 : INT := G1 + 1;
END_VAR";

    let (library, codes) = resolved(&[&parse(source, &opts())], &opts());

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(7, integer_value(&library, "G2"));
}

#[test]
fn apply_when_variable_names_global_expression_constant_then_folds() {
    let source = "
VAR_GLOBAL CONSTANT
    G1 : INT := 2 * 3;
END_VAR
FUNCTION_BLOCK fb
VAR
    x : INT := G1 * 2;
END_VAR
END_FUNCTION_BLOCK";

    let (library, codes) = resolved(&[&parse(source, &opts())], &opts());

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(12, integer_value(&library, "x"));
}

#[test]
fn apply_when_list_constant_names_earlier_expression_constant_through_list_then_folds() {
    let list = global_variable_list(
        "GVL",
        "VAR_GLOBAL CONSTANT
    cLimit : INT := 2 + 3;
    cDouble : INT := GVL.cLimit * 2;
END_VAR",
        &opts(),
    );

    let (library, codes) = resolved(&[&list], &opts());

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(10, integer_value(&library, "cDouble"));
}

#[test]
fn apply_when_string_constant_names_constant_initialized_by_name_then_folds() {
    let source = "
FUNCTION_BLOCK fb
VAR CONSTANT
    NAME : STRING := 'pump';
    COPY : STRING := NAME;
    COPY2 : STRING := COPY;
END_VAR
END_FUNCTION_BLOCK";

    let (library, codes) = resolved(&[&parse(source, &opts())], &opts());

    assert!(codes.is_empty(), "{codes:?}");
    let copy = cast!(
        &find_var_decl(&library, "COPY2").initializer,
        InitialValueAssignmentKind::String
    );
    let literal: String = copy.initial_value.as_ref().unwrap().value.iter().collect();
    assert_eq!("pump", literal);
}

/// `B` names `C`, which is declared after it, so `B` is not known when the
/// constants are registered, and `A`, which names `B`, does not reduce.
#[test]
fn analyze_when_constant_names_one_whose_link_is_declared_later_then_p4038() {
    let source = function_block("A : INT := B + 1;\n    B : INT := C + 1;\n    C : INT := 1 + 1;");

    assert_eq!(
        analyzed_codes(&source, &opts()),
        codes(&[
            Problem::InitializerNotConstantExpression,
            Problem::ConstantMustHaveInitializer,
        ])
    );
}

#[test]
fn analyze_when_constants_name_each_other_then_p4038_for_each() {
    let source = function_block("A : INT := B + 1;\n    B : INT := A + 1;");

    assert_eq!(
        analyzed_codes(&source, &opts()),
        codes(&[
            Problem::InitializerNotConstantExpression,
            Problem::InitializerNotConstantExpression,
            Problem::ConstantMustHaveInitializer,
            Problem::ConstantMustHaveInitializer,
        ])
    );
}

/// Without the flag each expression is reported as P4037, and the constant
/// that names another is not also reported as uninitialized.
#[test]
fn analyze_when_flag_disabled_then_p4037_for_each_expression_alone() {
    let source = function_block("d2r : LREAL := 3.0/180.0;\n    s : LREAL := d2r/3600.0;");
    let options = CompilerOptions::from_dialect(Dialect::Iec61131_3Ed2);

    assert_eq!(
        analyzed_codes(&source, &options),
        codes(&[
            Problem::ConstantInitializerExpressionNotAllowed,
            Problem::ConstantInitializerExpressionNotAllowed,
        ])
    );
}
