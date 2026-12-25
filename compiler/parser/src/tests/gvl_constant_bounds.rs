//! The bound of an array or a subrange type that names a constant through
//! the global variable list (GVL) that declares it
//! (`ARRAY[0..GVL.cLimit] OF INT`, `UINT(1..GVL.cLimit)`).

use super::common::*;
use dsl::common::{ConstantRef, SignedIntegerRef};

/// An array bound may be a constant expression, so a name through a GVL
/// is kept as one, for the analyzer to evaluate.
#[test]
fn parse_when_array_bound_names_gvl_constant_then_bound_is_structured_variable() {
    let lib = parse_text(
        "PROGRAM main
VAR
    arr : ARRAY[0..GVL.cLimit] OF INT;
END_VAR
END_PROGRAM",
    );

    let prog = cast!(&lib.elements[0], LibraryElementKind::ProgramDeclaration);
    let array = cast!(
        &prog.variables[0].initializer,
        InitialValueAssignmentKind::Array
    );
    let subranges = cast!(&array.spec, SpecificationKind::Inline);
    let bound = cast!(
        &fixed_bounds(subranges)[0].end,
        SignedIntegerRef::Expression
    );
    let variable = cast!(&bound.kind, ExprKind::Variable);
    assert_eq!(variable.to_string(), "GVL.cLimit");
}

#[test]
fn parse_when_subrange_type_bound_names_gvl_constant_then_constant_ref_has_gvl() {
    let lib = parse_text("TYPE T : UINT(1..GVL.cLimit); END_TYPE");

    let decl = cast!(&lib.elements[0], LibraryElementKind::DataTypeDeclaration);
    let decl = cast!(decl, DataTypeDeclarationKind::Subrange);
    let spec = cast!(&decl.spec, SpecificationKind::Inline);
    let constant = cast!(&spec.subrange.end, SignedIntegerRef::Constant);
    let ConstantRef { list, name } = constant.as_ref();
    assert_eq!(list.as_ref().unwrap(), &Id::from("GVL"));
    assert_eq!(name, &Id::from("cLimit"));
}
