//! Tests of a bound that names a constant through the global variable list
//! (GVL) that declares it (`ARRAY[0..GVL.cLimit] OF INT`,
//! `UINT(1..GVL.cLimit)`).

use super::*;
use crate::library_files::LibraryFiles;
use crate::test_helpers::global_variable_list;
use crate::xform_resolve_list_variables::{self, ListNames};

/// The GVL `GVL` declaring the constant `cLimit`.
fn limit_gvl() -> Library {
    global_variable_list(
        "GVL",
        "VAR_GLOBAL CONSTANT
    cLimit : INT := 5;
END_VAR",
        &enabled(),
    )
}

/// A program whose array's bound names `cLimit` alone.
const BARE_BOUND: &str = "PROGRAM main
VAR
    arr : ARRAY[0..cLimit] OF INT;
END_VAR
END_PROGRAM";

/// `limit_gvl` and the elements of `source`, as one library.
fn with_limit_gvl(source: &str) -> Library {
    list_variables_resolved(limit_gvl().extend(parse(source)))
}

/// `lib` as this pass gets it: the names of the GVLs' variables are recorded.
fn list_variables_resolved(lib: Library) -> Library {
    let names = ListNames::of_library(&lib, &LibraryFiles::default(), Default::default());
    let (lib, diagnostics) = xform_resolve_list_variables::apply(lib, &names).unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    lib
}

#[test]
fn apply_when_array_bound_names_gvl_constant_then_resolves_to_value() {
    let lib = with_limit_gvl(
        "PROGRAM main
VAR
    arr : ARRAY[0..GVL.cLimit] OF INT;
END_VAR
END_PROGRAM",
    );

    let lib = resolved(lib, &enabled());

    let subranges = get_array_subranges(find_var_decl(&lib, "arr"));
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 5));
}

/// TcUnit's `GVL_TcUnit` sizes an array declared in one GVL with a
/// constant of another.
#[test]
fn apply_when_gvl_array_bound_names_other_gvl_constant_then_resolves_to_value() {
    let data = global_variable_list(
        "GVL_Data",
        "VAR_GLOBAL
    arr : ARRAY[1..GVL.cLimit] OF INT;
END_VAR",
        &enabled(),
    );

    let lib = resolved(
        list_variables_resolved(limit_gvl().extend(data)),
        &enabled(),
    );

    let LibraryElementKind::GlobalVariableList(gvl) = &lib.elements[1] else {
        panic!("expected the GVL GVL_Data");
    };
    let subranges = get_array_subranges(&gvl.variables[0]);
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 5));
}

/// A bound expression may use the GVL's constant like any other constant.
#[test]
fn apply_when_array_bound_expression_uses_gvl_constant_then_resolves_to_value() {
    let lib = with_limit_gvl(
        "PROGRAM main
VAR
    arr : ARRAY[0..GVL.cLimit - 1] OF INT;
END_VAR
END_PROGRAM",
    );

    let lib = resolved(lib, &enabled());

    let subranges = get_array_subranges(find_var_decl(&lib, "arr"));
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 4));
}

#[test]
fn apply_when_subrange_type_bound_names_gvl_constant_then_resolves_to_value() {
    let lib = with_limit_gvl("TYPE T : UINT(1..GVL.cLimit); END_TYPE");

    let lib = resolved(lib, &enabled());

    let LibraryElementKind::DataTypeDeclaration(DataTypeDeclarationKind::Subrange(decl)) =
        &lib.elements[1]
    else {
        panic!("expected the subrange type T");
    };
    let spec = cast!(&decl.spec, SpecificationKind::Inline);
    assert_eq!(signed_integer_ref_value(&spec.subrange.end), (false, 5));
}

#[test]
fn apply_when_array_bound_names_constant_gvl_does_not_declare_then_p4030() {
    let lib = with_limit_gvl(
        "PROGRAM main
VAR
    arr : ARRAY[0..GVL.cOther] OF INT;
END_VAR
END_PROGRAM",
    );

    let diagnostics = diagnostics_of(lib, &enabled());

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        Problem::UndefinedConstantReference.code()
    );
}

#[test]
fn apply_when_array_bound_names_undeclared_gvl_then_p4030() {
    let lib = with_limit_gvl(
        "PROGRAM main
VAR
    arr : ARRAY[0..GVL_Other.cLimit] OF INT;
END_VAR
END_PROGRAM",
    );

    let diagnostics = diagnostics_of(lib, &enabled());

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        Problem::UndefinedConstantReference.code()
    );
}

/// A variable that the POU declares with the GVL's name hides the GVL, as
/// it does for an initializer.
#[test]
fn apply_when_pou_variable_named_like_gvl_then_gvl_constant_is_hidden() {
    let lib = with_limit_gvl(
        "PROGRAM main
VAR
    GVL : INT;
    arr : ARRAY[0..GVL.cLimit] OF INT;
END_VAR
END_PROGRAM",
    );

    let diagnostics = diagnostics_of(lib, &enabled());

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        Problem::UndefinedConstantReference.code()
    );
}

#[test]
fn apply_when_array_bound_names_gvl_constant_without_gvl_then_resolves_to_value() {
    let lib = with_limit_gvl(BARE_BOUND);

    let lib = resolved(lib, &enabled());

    let subranges = get_array_subranges(find_var_decl(&lib, "arr"));
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 5));
}

/// A `qualified_only` GVL's constant is reached through the GVL's name only.
#[test]
fn apply_when_array_bound_names_qualified_only_constant_without_gvl_then_p4030() {
    let mut lib = limit_gvl();
    let LibraryElementKind::GlobalVariableList(gvl) = &mut lib.elements[0] else {
        panic!("expected the GVL GVL");
    };
    gvl.qualified_only = true;
    let lib = list_variables_resolved(lib.extend(parse(BARE_BOUND)));

    let diagnostics = diagnostics_of(lib, &enabled());

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        Problem::UndefinedConstantReference.code()
    );
}

#[test]
fn apply_when_array_bound_names_gvl_constant_and_flag_disabled_then_p4029() {
    let lib = with_limit_gvl(
        "PROGRAM main
VAR
    arr : ARRAY[0..GVL.cLimit] OF INT;
END_VAR
END_PROGRAM",
    );

    let diagnostics = diagnostics_of(lib, &CompilerOptions::default());

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        Problem::ConstantTypeParamNotAllowed.code()
    );
}
