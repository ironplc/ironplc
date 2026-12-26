//! Tests of [`Library::global_variables`] and
//! [`InitialValueAssignmentKind::innermost_type_name`], which together give
//! the types the globals of a library are declared with.

use crate::common::{
    ArrayBounds, ArrayElementType, ArrayInitialValueAssignment, ArraySubranges, GlobalVariableList,
    InitialValueAssignmentKind, Library, LibraryElementKind, RefSyntax, ReferenceInitializer,
    ReferenceTarget, SpecificationKind, TypeName, VarDecl,
};
use crate::configuration::{ConfigurationDeclaration, ResourceDeclaration};
use crate::core::Id;

/// The names of `globals`, in order.
fn names(globals: Vec<&VarDecl>) -> Vec<String> {
    globals
        .iter()
        .filter_map(|decl| decl.identifier.symbolic_id())
        .map(|name| name.original().to_string())
        .collect()
}

/// The innermost type name of each of `globals`, in order.
fn type_names(globals: Vec<&VarDecl>) -> Vec<String> {
    globals
        .iter()
        .filter_map(|decl| decl.initializer.innermost_type_name())
        .map(|name| name.id.original().to_string())
        .collect()
}

/// `name`, declared with `initializer`.
fn declared(name: &str, initializer: InitialValueAssignmentKind) -> VarDecl {
    VarDecl {
        initializer,
        ..VarDecl::simple(name, "INT")
    }
}

/// A library with a global of each kind.
fn library() -> Library {
    Library {
        elements: vec![
            LibraryElementKind::GlobalVarDeclarations(vec![VarDecl::function_block("top", "CNT")]),
            LibraryElementKind::GlobalVariableList(GlobalVariableList {
                name: Id::from("GVL"),
                qualified_only: false,
                variables: vec![VarDecl::simple("listed", "INT")],
            }),
            LibraryElementKind::ConfigurationDeclaration(ConfigurationDeclaration {
                name: Id::from("config"),
                global_var: vec![VarDecl::simple("configured", "INT")],
                resource_decl: vec![ResourceDeclaration {
                    name: Id::from("res"),
                    resource: Id::from("PLC"),
                    global_vars: vec![VarDecl::simple("resourced", "INT")],
                    tasks: vec![],
                    programs: vec![],
                }],
                fb_inits: vec![],
                located_var_inits: vec![],
            }),
        ],
    }
}

#[test]
fn global_variables_when_each_kind_of_global_then_all_in_library_order() {
    assert_eq!(
        names(library().global_variables()),
        ["top", "listed", "configured", "resourced"]
    );
}

#[test]
fn global_variables_when_no_globals_then_none() {
    assert!(Library::new().global_variables().is_empty());
}

#[test]
fn innermost_type_name_when_named_type_then_that_type() {
    let decls = [
        VarDecl::function_block("instance", "CNT"),
        VarDecl::simple("count", "INT"),
    ];
    assert_eq!(type_names(decls.iter().collect()), ["CNT", "INT"]);
}

#[test]
fn innermost_type_name_when_array_spelled_in_place_then_element_type() {
    let array = declared(
        "instances",
        InitialValueAssignmentKind::Array(ArrayInitialValueAssignment {
            spec: SpecificationKind::Inline(ArraySubranges {
                bounds: ArrayBounds::Fixed(vec![]),
                type_name: ArrayElementType::Named(TypeName::from("CNT")),
                ref_to: None,
            }),
            initial_values: vec![],
        }),
    );
    assert_eq!(type_names(vec![&array]), ["CNT"]);
}

#[test]
fn innermost_type_name_when_reference_spelled_in_place_then_type_referred_to() {
    let pointer = declared(
        "current",
        InitialValueAssignmentKind::Reference(ReferenceInitializer {
            target: ReferenceTarget::Named(TypeName::from("FB_Suite")),
            initial_value: None,
            syntax: RefSyntax::PointerTo,
        }),
    );
    assert_eq!(type_names(vec![&pointer]), ["FB_Suite"]);
}
