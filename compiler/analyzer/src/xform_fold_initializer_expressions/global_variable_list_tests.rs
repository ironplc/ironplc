//! Tests of an initializer that names a constant through a global variable
//! list (`a : INT := GVL.cLimit;`), the way a TwinCAT program uses a
//! constant from a `.TcGVL`.
//!
//! The list is a library of its own, as each `.TcGVL` is, and the program
//! is analyzed with it.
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

/// The `qualified_only` list `GVL`: one constant, `cLimit`, and one variable
/// that is not constant, `nVar`.
fn gvl() -> Library {
    global_variable_list(
        "GVL",
        "{attribute 'qualified_only'}
VAR_GLOBAL CONSTANT
    cLimit : INT := 5;
END_VAR
VAR_GLOBAL
    nVar : INT := 7;
END_VAR",
        &opts(),
    )
}

/// A program `main` that declares `variables`, with the alias `T_Count` of
/// `INT` available to it.
fn program(variables: &str) -> Library {
    let source = format!(
        "
TYPE
    T_Count : INT := 0;
END_TYPE
PROGRAM main
VAR
    {variables}
END_VAR
END_PROGRAM"
    );
    parse_program(&source, &FileId::default(), &opts()).unwrap()
}

/// The magnitude of the integer literal `name` starts at after the fold.
fn integer_value(library: &Library, name: &str) -> u128 {
    let simple = cast!(
        &find_var_decl(library, name).initializer,
        InitialValueAssignmentKind::Simple
    );
    let lit = cast!(
        simple.initial_value.as_ref().unwrap(),
        ConstantKind::IntegerLiteral
    );
    lit.value.value.value
}

/// The library and the problem codes after type resolution of `libraries`,
/// which is where the fold runs.
fn resolved(libraries: &[&Library]) -> (Library, Vec<String>) {
    let (library, context) = resolve_types(libraries, &opts()).unwrap();
    let codes = context
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect();
    (library, codes)
}

/// The problem codes `analyze` reports for `libraries`, in order.
fn analyzed_codes(libraries: &[&Library]) -> Vec<String> {
    let (_, context) = analyze(libraries, &opts()).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect()
}

#[test]
fn apply_when_initializer_names_constant_through_list_then_variable_starts_at_its_value() {
    let (library, codes) = resolved(&[&gvl(), &program("a : INT := GVL.cLimit;")]);

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(5, integer_value(&library, "a"));
}

#[test]
fn apply_when_alias_type_initialized_through_list_then_variable_starts_at_its_value() {
    let (library, codes) = resolved(&[&gvl(), &program("a : T_Count := GVL.cLimit;")]);

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(5, integer_value(&library, "a"));
}

#[test]
fn apply_when_list_and_constant_written_in_other_case_then_resolves() {
    let (library, codes) = resolved(&[&gvl(), &program("a : INT := gvl.CLIMIT;")]);

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(5, integer_value(&library, "a"));
}

#[test]
fn apply_when_expression_uses_constant_through_list_then_folds() {
    let (library, codes) = resolved(&[&gvl(), &program("a : INT := GVL.cLimit + 1;")]);

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(6, integer_value(&library, "a"));
}

#[test]
fn apply_when_list_constant_names_another_through_list_then_folds() {
    let list = global_variable_list(
        "GVL",
        "VAR_GLOBAL CONSTANT
    cLimit : INT := 5;
    cDouble : INT := GVL.cLimit * 2;
END_VAR",
        &opts(),
    );

    let (library, codes) = resolved(&[&list]);

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(10, integer_value(&library, "cDouble"));
}

#[test]
fn apply_when_type_default_names_constant_through_list_then_default_is_its_value() {
    let source = "
TYPE
    T_Limit : INT := GVL.cLimit;
END_TYPE";
    let types = parse_program(source, &FileId::default(), &opts()).unwrap();

    let (library, codes) = resolved(&[&gvl(), &types]);

    assert!(codes.is_empty(), "{codes:?}");
    let default = library
        .elements
        .iter()
        .find_map(|element| match element {
            LibraryElementKind::DataTypeDeclaration(DataTypeDeclarationKind::Simple(simple))
                if simple.type_name == TypeName::from("T_Limit") =>
            {
                let init = cast!(&simple.spec_and_init, InitialValueAssignmentKind::Simple);
                init.initial_value.clone()
            }
            _ => None,
        })
        .unwrap();
    let lit = cast!(&default, ConstantKind::IntegerLiteral);
    assert_eq!(5, lit.value.value.value);
}

#[test]
fn analyze_when_two_lists_declare_same_name_then_no_diagnostic() {
    let other = global_variable_list(
        "GVL_Other",
        "VAR_GLOBAL CONSTANT
    cLimit : INT := 9;
END_VAR",
        &opts(),
    );
    let main = program("a : INT := GVL.cLimit; b : INT := GVL_Other.cLimit;");

    let (library, codes) = resolved(&[&gvl(), &other, &main]);

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(5, integer_value(&library, "a"));
    assert_eq!(9, integer_value(&library, "b"));
    assert!(analyzed_codes(&[&gvl(), &other, &main]).is_empty());
}

/// Two objects with the same list name are one namespace, so a name both
/// declare is declared twice in it.
#[test]
fn analyze_when_two_lists_with_same_list_name_declare_same_variable_then_p4014() {
    let again = global_variable_list(
        "GVL",
        "VAR_GLOBAL CONSTANT
    cLimit : INT := 9;
END_VAR",
        &opts(),
    );

    assert_eq!(
        codes(&[Problem::SymbolDeclDuplicated]),
        analyzed_codes(&[&gvl(), &again])
    );
}

#[test]
fn analyze_when_initializer_names_qualified_only_constant_by_bare_name_then_p4038() {
    assert_eq!(
        codes(&[Problem::InitializerNotConstantExpression]),
        analyzed_codes(&[&gvl(), &program("a : INT := cLimit;")])
    );
}

/// A constant of a list may name an earlier one by its bare name.
#[test]
fn apply_when_list_constant_names_another_by_bare_name_then_folds() {
    let list = global_variable_list(
        "GVL",
        "VAR_GLOBAL CONSTANT
    cLimit : INT := 5;
    cDouble : INT := cLimit * 2;
END_VAR",
        &opts(),
    );

    let (library, codes) = resolved(&[&list, &program("a : INT := cDouble;")]);

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(10, integer_value(&library, "cDouble"));
    assert_eq!(10, integer_value(&library, "a"));
}

#[test]
fn analyze_when_initializer_names_list_variable_that_is_not_constant_then_p4038() {
    assert_eq!(
        codes(&[Problem::InitializerNotConstantExpression]),
        analyzed_codes(&[&gvl(), &program("a : INT := GVL.nVar;")])
    );
}

#[test]
fn analyze_when_initializer_names_constant_through_another_list_then_p4038() {
    assert_eq!(
        codes(&[Problem::InitializerNotConstantExpression]),
        analyzed_codes(&[&gvl(), &program("a : INT := GVL_Other.cLimit;")])
    );
}

/// A local variable with the list's name hides the list: `GVL.cLimit` is
/// the local structure's field, which is no constant, not the list's
/// constant.
#[test]
fn analyze_when_local_variable_has_list_name_then_p4038() {
    let source = "
TYPE
    ST_S : STRUCT
        cLimit : INT := 9;
    END_STRUCT;
END_TYPE
PROGRAM main
VAR
    GVL : ST_S;
    a : INT := GVL.cLimit;
END_VAR
END_PROGRAM";
    let main = parse_program(source, &FileId::default(), &opts()).unwrap();

    assert_eq!(
        codes(&[Problem::InitializerNotConstantExpression]),
        analyzed_codes(&[&gvl(), &main])
    );
}

/// The declared-type check of a bare constant's name applies to a name
/// reached through a list too.
#[test]
fn analyze_when_list_constant_type_does_not_fit_then_p4022() {
    assert_eq!(
        codes(&[Problem::InitializerTypeMismatch]),
        analyzed_codes(&[&gvl(), &program("a : SINT := GVL.cLimit;")])
    );
}
