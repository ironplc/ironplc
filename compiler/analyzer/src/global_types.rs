//! The types the globals of a library are declared with.
//!
//! Lowering gives every global storage, whether or not a body names it, so
//! a type a global is declared with is used by the program as surely as one
//! a program declares a variable of: a function block whose only instance
//! is a global is still run, and its body has to be lowered. The
//! reachability that decides which bodies are lowered starts from these
//! types as well as from the programs (`xform_toposort_declarations`).

use ironplc_dsl::common::{
    InitialValueAssignmentKind, Library, LibraryElementKind, SpecificationKind, TypeReference,
    VarDecl,
};
use ironplc_dsl::core::Id;

/// The name of each type a global of `lib` is declared with: a top-level
/// `VAR_GLOBAL`, a named global variable list's, a configuration's and a
/// resource's. For an array spelled in place it is the element type, and
/// for a reference spelled in place the type it refers to. A global whose
/// type has no name gives none.
pub(crate) fn global_type_names(lib: &Library) -> Vec<Id> {
    let mut names = Vec::new();
    for element in &lib.elements {
        let globals: Vec<&VarDecl> = match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => decls.iter().collect(),
            LibraryElementKind::GlobalVariableList(list) => list.variables.iter().collect(),
            LibraryElementKind::ConfigurationDeclaration(config) => config
                .global_var
                .iter()
                .chain(
                    config
                        .resource_decl
                        .iter()
                        .flat_map(|resource| &resource.global_vars),
                )
                .collect(),
            LibraryElementKind::DataTypeDeclaration(_)
            | LibraryElementKind::FunctionDeclaration(_)
            | LibraryElementKind::FunctionBlockDeclaration(_)
            | LibraryElementKind::ProgramDeclaration(_)
            | LibraryElementKind::InterfaceDeclaration(_) => continue,
        };
        names.extend(
            globals
                .into_iter()
                .filter_map(|decl| type_name(&decl.initializer)),
        );
    }
    names
}

/// The name of the type `initializer` declares a variable with, looking
/// through an array or a reference spelled in place.
fn type_name(initializer: &InitialValueAssignmentKind) -> Option<Id> {
    match initializer {
        InitialValueAssignmentKind::Array(array) => match &array.spec {
            SpecificationKind::Named(name) => Some(name.id.clone()),
            SpecificationKind::Inline(subranges) => {
                subranges.type_name.named_type().map(|name| name.id)
            }
        },
        InitialValueAssignmentKind::Reference(reference) => {
            reference.target.innermost_type_name().map(|name| name.id)
        }
        other => match other.type_reference() {
            TypeReference::Named(name) => Some(name.id),
            TypeReference::Inline | TypeReference::Unspecified => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use ironplc_dsl::core::FileId;
    use ironplc_parser::options::{CompilerOptions, Dialect};
    use ironplc_parser::parse_program;

    use super::*;

    fn names(source: &str) -> Vec<String> {
        let options = CompilerOptions::from_dialect(Dialect::TwinCat);
        let library = parse_program(source, &FileId::default(), &options).unwrap();
        global_type_names(&library)
            .iter()
            .map(|name| name.original().to_string())
            .collect()
    }

    #[test]
    fn global_type_names_when_top_level_globals_then_each_named_type() {
        assert_eq!(
            names(
                "VAR_GLOBAL
                   a : CNT;
                   b : ARRAY[0..1] OF CNT;
                   p : POINTER TO FB_Suite;
                   n : INT := 1;
                   s : INT(0..9);
                 END_VAR"
            ),
            ["CNT", "CNT", "FB_Suite", "INT"]
        );
    }

    #[test]
    fn global_type_names_when_configuration_and_resource_globals_then_both() {
        assert_eq!(
            names(
                "CONFIGURATION config
                   VAR_GLOBAL g : CNT; END_VAR
                   RESOURCE res ON PLC
                     VAR_GLOBAL h : TON; END_VAR
                     TASK t(INTERVAL := T#100ms, PRIORITY := 1);
                     PROGRAM p WITH t : main;
                   END_RESOURCE
                 END_CONFIGURATION"
            ),
            ["CNT", "TON"]
        );
    }

    #[test]
    fn global_type_names_when_no_globals_then_none() {
        assert!(names("PROGRAM main VAR x : CNT; END_VAR END_PROGRAM").is_empty());
    }
}
