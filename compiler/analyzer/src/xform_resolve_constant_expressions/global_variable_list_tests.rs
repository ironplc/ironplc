//! Tests of a bound that names a constant through a named global variable
//! list (`ARRAY[1..GVL.N]`, `UINT(0..GVL.N)`), the way a TwinCAT program
//! sizes arrays and subranges from a `.TcGVL` (TcUnit's
//! `GVL_Param_TcUnit.MaxNumberOfTestSuites`).
//!
//! The list is a library of its own, as each `.TcGVL` is, and is analyzed
//! together with the program.
use super::*;
use crate::stages::analyze;
use crate::test_helpers::{codes, global_variable_list};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::Dialect;
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use ironplc_test::cast;
use rstest::rstest;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// The list `GVL`: the integer constants `N` = 4 and `M` = 3, a `REAL`
/// constant and a variable that is not constant.
fn gvl() -> Library {
    global_variable_list(
        "GVL",
        "{attribute 'qualified_only'}
VAR_GLOBAL CONSTANT
    N : UINT := 4;
    M : INT := 3;
    R : REAL := 2.5;
END_VAR
VAR_GLOBAL
    V : INT := 7;
END_VAR",
        &twincat(),
    )
}

/// The list and `source`, as one library.
fn with_gvl(source: &str, options: &CompilerOptions) -> Library {
    let mut lib = gvl();
    lib.elements.extend(
        parse_program(source, &FileId::default(), options)
            .unwrap()
            .elements,
    );
    lib
}

/// A program `main` declaring `variables`.
fn program(variables: &str) -> String {
    format!(
        "
PROGRAM main
VAR
    {variables}
END_VAR
END_PROGRAM"
    )
}

fn resolved(source: &str) -> Library {
    let (lib, diagnostics) = apply(with_gvl(source, &twincat()), &twincat()).unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    lib
}

fn diagnostics_of(source: &str, options: &CompilerOptions) -> Vec<Diagnostic> {
    apply(with_gvl(source, options), options).unwrap().1
}

/// The variable `name` of the first program in `lib`.
fn var<'a>(lib: &'a Library, name: &str) -> &'a VarDecl {
    lib.elements
        .iter()
        .find_map(|e| match e {
            LibraryElementKind::ProgramDeclaration(p) => Some(p),
            _ => None,
        })
        .unwrap()
        .variables
        .iter()
        .find(|v| v.identifier.to_string().eq_ignore_ascii_case(name))
        .unwrap()
}

fn value(bound: &SignedIntegerRef) -> i128 {
    let si = cast!(bound, SignedIntegerRef::Literal);
    let magnitude = si.value.value as i128;
    if si.is_neg {
        -magnitude
    } else {
        magnitude
    }
}

fn range(subrange: &Subrange) -> (i128, i128) {
    (value(&subrange.start), value(&subrange.end))
}

/// The `(lower, upper)` bounds of each dimension of the array `name`.
fn array_bounds(lib: &Library, name: &str) -> Vec<(i128, i128)> {
    let arr = cast!(
        &var(lib, name).initializer,
        InitialValueAssignmentKind::Array
    );
    let spec = cast!(&arr.spec, ArraySpecificationKind::Inline);
    spec.ranges.iter().map(range).collect()
}

/// The `(lower, upper)` bounds of the subrange variable `name`.
fn subrange_bounds(lib: &Library, name: &str) -> (i128, i128) {
    let sub = cast!(
        &var(lib, name).initializer,
        InitialValueAssignmentKind::Subrange
    );
    let spec = cast!(&sub.spec, SpecificationKind::Inline);
    range(&spec.subrange)
}

#[rstest]
#[case::upper("1..GVL.N", vec![(1, 4)])]
#[case::lower("GVL.M..10", vec![(3, 10)])]
#[case::expression("0..GVL.N - 1", vec![(0, 3)])]
#[case::parenthesised("0..(GVL.N - 1)", vec![(0, 3)])]
#[case::mixed("0..2 * GVL.M - 1", vec![(0, 5)])]
#[case::case_insensitive("1..gvl.n", vec![(1, 4)])]
#[case::two_dimensions("1..GVL.N, 0..GVL.M", vec![(1, 4), (0, 3)])]
fn apply_when_array_bound_names_list_constant_then_resolves_to_value(
    #[case] bounds: &str,
    #[case] expected: Vec<(i128, i128)>,
) {
    let lib = resolved(&program(&format!("a : ARRAY[{bounds}] OF INT;")));
    assert_eq!(array_bounds(&lib, "a"), expected);
}

#[rstest]
#[case::upper("UINT(0..GVL.N)", (0, 4))]
#[case::lower("INT(GVL.M..10)", (3, 10))]
#[case::both("INT(GVL.M..GVL.N)", (3, 4))]
#[case::with_initial_value("UINT(0..GVL.N) := 0", (0, 4))]
fn apply_when_subrange_bound_names_list_constant_then_resolves_to_value(
    #[case] spec: &str,
    #[case] expected: (i128, i128),
) {
    let lib = resolved(&program(&format!("s : {spec};")));
    assert_eq!(subrange_bounds(&lib, "s"), expected);
}

#[rstest]
#[case::list_not_defined("a : ARRAY[1..NOPE.N] OF INT;", "not defined")]
#[case::member_not_defined("a : ARRAY[1..GVL.NOPE] OF INT;", "no integer constant")]
#[case::member_not_constant("a : ARRAY[1..GVL.V] OF INT;", "no integer constant")]
#[case::member_not_integer("a : ARRAY[1..GVL.R] OF INT;", "no integer constant")]
#[case::in_expression("a : ARRAY[0..GVL.NOPE - 1] OF INT;", "no integer constant")]
#[case::subrange("s : UINT(0..GVL.NOPE);", "no integer constant")]
fn apply_when_list_reference_names_no_constant_then_undefined_constant(
    #[case] variables: &str,
    #[case] says: &str,
) {
    let diagnostics = diagnostics_of(&program(variables), &twincat());
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].code,
        Problem::UndefinedConstantReference.code()
    );
    assert!(
        diagnostics[0].primary.message.contains(says),
        "{}",
        diagnostics[0].primary.message
    );
}

#[test]
fn apply_when_variable_has_list_name_then_list_hidden() {
    let source = "
FUNCTION_BLOCK fb
VAR
    GVL : INT;
    a : ARRAY[1..GVL.N] OF INT;
END_VAR
END_FUNCTION_BLOCK";
    let diagnostics = diagnostics_of(source, &twincat());
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(diagnostics[0]
        .primary
        .message
        .contains("is a variable here"));
}

#[rstest]
#[case::array("a : ARRAY[1..GVL.N] OF INT;")]
#[case::subrange("s : UINT(0..GVL.N);")]
fn apply_when_list_bound_and_flag_disabled_then_extension_error(#[case] variables: &str) {
    let options = CompilerOptions::default();
    let diagnostics = diagnostics_of(&program(variables), &options);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].code,
        Problem::ConstantTypeParamNotAllowed.code()
    );
    assert!(diagnostics[0].primary.message.contains("GVL.N"));
}

/// The TcUnit shapes together: a structure field and a function block
/// variable sized by the list, a subrange with an initial value, and a
/// method returning a subrange, analyzed with no diagnostics.
#[test]
fn analyze_when_types_sized_by_list_constants_then_no_diagnostics() {
    let source = "
TYPE ST_Result :
STRUCT
    Identity : UINT(0..GVL.N);
    Values : ARRAY[1..GVL.M] OF UINT(1..GVL.N);
END_STRUCT
END_TYPE
FUNCTION_BLOCK FB_Suite
VAR
    Count : UINT(0..GVL.N) := 0;
    Results : ARRAY[1..GVL.N] OF ST_Result;
END_VAR
METHOD GetCount : UINT(0..GVL.N)
GetCount := Count;
END_METHOD
Results[1].Identity := Count;
END_FUNCTION_BLOCK";
    let lib = with_gvl(source, &twincat());
    let (_, context) = analyze(&[&lib], &twincat()).unwrap();
    assert!(
        context.diagnostics().is_empty(),
        "{:?}",
        context.diagnostics()
    );
}

#[rstest]
#[case::subrange_value("s : UINT(0..GVL.N);", "s := 5;", Problem::ConstantOverflow)]
#[case::array_index(
    "a : ARRAY[1..GVL.N] OF INT;",
    "a[5] := 1;",
    Problem::ArrayIndexOutOfBounds
)]
fn analyze_when_value_past_list_bound_then_out_of_range_error(
    #[case] variables: &str,
    #[case] body: &str,
    #[case] expected: Problem,
) {
    let source = format!(
        "
PROGRAM main
VAR
    {variables}
END_VAR
    {body}
END_PROGRAM"
    );
    let lib = with_gvl(&source, &twincat());
    let (_, context) = analyze(&[&lib], &twincat()).unwrap();
    let found: Vec<_> = context
        .diagnostics()
        .iter()
        .map(|d| d.code.as_str())
        .collect();
    assert_eq!(found, codes(&[expected]));
}
