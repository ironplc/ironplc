//! Tests of an array bound written as a constant expression
//! (`ARRAY[0..N - 1]`): evaluated to a literal when it reduces, rejected
//! when it does not or when the extension is off.

use super::tests::apply;
use super::*;
use crate::stages::analyze;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::Dialect;
use ironplc_parser::parse_program;
use ironplc_test::cast;
use rstest::rstest;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

fn parse(src: &str) -> Library {
    parse_program(src, &FileId::default(), &twincat()).unwrap()
}

/// A program with global constant `N` = 4, local constant `M` = 3 and one
/// array `a` with the given bounds.
fn program(bounds: &str) -> String {
    format!(
        "
        VAR_GLOBAL CONSTANT
            N : INT := 4;
        END_VAR
        PROGRAM main
        VAR CONSTANT
            M : UINT := 3;
        END_VAR
        VAR
            a : ARRAY[{bounds}] OF INT;
        END_VAR
        END_PROGRAM
        "
    )
}

/// The `(lower, upper)` values of every dimension of `a`.
fn bounds_of(lib: &Library) -> Vec<(i128, i128)> {
    let prog = lib
        .elements
        .iter()
        .find_map(|e| match e {
            LibraryElementKind::ProgramDeclaration(p) => Some(p),
            _ => None,
        })
        .unwrap();
    let arr = cast!(
        &prog.variables[1].initializer,
        InitialValueAssignmentKind::Array
    );
    let spec = cast!(&arr.spec, ArraySpecificationKind::Inline);
    cast!(&spec.bounds, ArrayBounds::Fixed)
        .iter()
        .map(|r| (value(&r.start), value(&r.end)))
        .collect()
}

fn value(r: &SignedIntegerRef) -> i128 {
    let si = cast!(r, SignedIntegerRef::Literal);
    let v = si.value.value as i128;
    if si.is_neg {
        -v
    } else {
        v
    }
}

fn diagnostic_codes(src: &str, options: &CompilerOptions) -> Vec<String> {
    let (_, diagnostics) = apply(parse(src), options).expect("fold produced a library");
    diagnostics.into_iter().map(|d| d.code).collect()
}

// The four bounds of the XAE probe for #2701 that do not use a GVL name, with
// `GVL_P.M` replaced by the local constant `M`.
#[rstest]
#[case::difference("0..N - 1", (0, 3))]
#[case::parenthesised("0..(N - 1)", (0, 3))]
#[case::product("0..N * 2", (0, 8))]
#[case::mixed("0..2 * M - 1", (0, 5))]
#[case::negative_lower("-N..N + 1", (-4, 5))]
#[case::sum("N + 1..N + M + 10", (5, 17))]
#[case::nested_parentheses("1..((N + M) * 2)", (1, 14))]
fn apply_when_bound_is_constant_expression_then_resolves_to_value(
    #[case] bounds: &str,
    #[case] expected: (i128, i128),
) {
    let (lib, diagnostics) = apply(parse(&program(bounds)), &twincat()).unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(bounds_of(&lib), vec![expected]);
}

#[test]
fn apply_when_expression_in_second_dimension_then_resolves_each() {
    let (lib, diagnostics) = apply(parse(&program("1..2, 0..N - 1")), &twincat()).unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(bounds_of(&lib), vec![(1, 2), (0, 3)]);
}

#[test]
fn apply_when_local_constant_of_other_pou_then_undefined_constant() {
    let src = "
        FUNCTION_BLOCK fb1
        VAR CONSTANT
            LOCAL_SIZE : INT := 10;
        END_VAR
        END_FUNCTION_BLOCK
        PROGRAM main
        VAR
            a : ARRAY[0..LOCAL_SIZE - 1] OF INT;
        END_VAR
        END_PROGRAM
        ";
    assert_eq!(
        diagnostic_codes(src, &twincat()),
        vec![Problem::UndefinedConstantReference.code()]
    );
}

#[rstest]
#[case::variable("0..x - 1", Problem::UndefinedConstantReference)]
#[case::function_call("0..SQRT(16)", Problem::ArrayBoundNotConstantExpression)]
#[case::real_literal("0..2.5 * N", Problem::ArrayBoundNotConstantExpression)]
#[case::qualified_name_of_undeclared_gvl("1..GVL_P.M", Problem::UndefinedConstantReference)]
#[case::division("0..N / 2", Problem::ArrayBoundNotConstantExpression)]
#[case::division_by_zero("0..N / 0", Problem::ArrayBoundNotConstantExpression)]
#[case::modulo("0..N MOD 3", Problem::ArrayBoundNotConstantExpression)]
#[case::power("0..N ** 2", Problem::ArrayBoundNotConstantExpression)]
#[case::operator_in_parentheses("0..(N / 2) + 1", Problem::ArrayBoundNotConstantExpression)]
fn apply_when_bound_does_not_reduce_then_error(#[case] bounds: &str, #[case] expected: Problem) {
    let src = format!(
        "
        VAR_GLOBAL CONSTANT
            N : INT := 4;
        END_VAR
        PROGRAM main
        VAR
            x : INT;
            a : ARRAY[{bounds}] OF INT;
        END_VAR
        END_PROGRAM
        "
    );
    assert_eq!(diagnostic_codes(&src, &twincat()), vec![expected.code()]);
}

#[test]
fn apply_when_expression_bound_and_flag_disabled_then_error() {
    let options = CompilerOptions {
        allow_top_level_var_global: true,
        ..CompilerOptions::default()
    };
    let src = program("0..N - 1");
    let lib = parse_program(&src, &FileId::default(), &options).unwrap();
    let (_, diagnostics) = apply(lib, &options).unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        Problem::ConstantTypeParamNotAllowed.code()
    );
    assert!(!diagnostics[0].help().is_empty());
}

/// With the extension off, a bound over declared constants reports only that
/// the extension is off, not a follow-on error from the later passes.
#[test]
fn analyze_when_expression_bound_and_flag_disabled_then_only_extension_error() {
    let options = CompilerOptions {
        allow_top_level_var_global: true,
        ..CompilerOptions::default()
    };
    let src = program("0..N - 1");
    let lib = parse_program(&src, &FileId::default(), &options).unwrap();
    let (_, context) = analyze(&[&lib], &options).unwrap();
    let codes: Vec<_> = context
        .diagnostics()
        .iter()
        .map(|d| d.code.as_str())
        .collect();
    assert_eq!(codes, vec![Problem::ConstantTypeParamNotAllowed.code()]);
}

#[test]
fn analyze_when_index_past_expression_bound_then_out_of_range_error() {
    let src = "
        VAR_GLOBAL CONSTANT
            N : INT := 4;
        END_VAR
        PROGRAM main
        VAR
            a : ARRAY[0..N - 1] OF INT;
        END_VAR
            a[N - 1] := 1;
            a[4] := 1;
        END_PROGRAM
        ";
    let (_, context) = analyze(&[&parse(src)], &twincat()).unwrap();
    let codes: Vec<_> = context
        .diagnostics()
        .iter()
        .map(|d| d.code.as_str())
        .collect();
    assert_eq!(codes, vec![Problem::ArrayIndexOutOfBounds.code()]);
}
