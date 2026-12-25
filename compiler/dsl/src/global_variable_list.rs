//! Provides the definition of a named global variable list (extension).

use crate::common::{HasVariables, VarDecl};
use crate::core::Id;
use crate::fold::Fold;
use crate::scope::ScopeBearing;
use crate::visitor::Visitor;
use dsl_macro_derive::Recurse;

/// A named global variable list: the `VAR_GLOBAL` blocks of one TwinCAT
/// `.TcGVL` object, together with the object's name (extension).
///
/// The name is a namespace. A variable the list declares is reached through
/// it (`GVL.cLimit`), not through the library-wide global scope that a
/// top-level `VAR_GLOBAL` block
/// ([`LibraryElementKind::GlobalVarDeclarations`]) declares into. The list
/// is a scope of its own for that reason: its variables are declared in
/// the list's scope, which no other declaration is nested in. Two lists
/// may then declare the same name (`GVL_IO.bStart` and `GVL_HMI.bStart`
/// are different variables), as TwinCAT allows, where top-level globals
/// would report a repeated declaration. Every list is named: none is a
/// default list whose variables are the library's top-level globals.
///
/// TwinCAT also resolves a variable's bare name (`cLimit`) for a list that
/// is not `{attribute 'qualified_only'}`. IronPLC does not yet
/// (<https://github.com/ironplc/ironplc/issues/2718>), although the list
/// records the attribute (`qualified_only`).
///
/// [`LibraryElementKind::GlobalVarDeclarations`]:
///     crate::common::LibraryElementKind::GlobalVarDeclarations
#[derive(Clone, Debug, PartialEq, Recurse)]
#[recurse(scope)]
pub struct GlobalVariableList {
    /// The list's name. TwinCAT keeps it outside the declaration text, in
    /// the object's `Name` attribute.
    pub name: Id,
    /// Whether the list has `{attribute 'qualified_only'}`, which TwinCAT
    /// gives to a list as a whole: its variables are then reached only
    /// through the list's name.
    #[recurse(ignore)]
    pub qualified_only: bool,
    /// The variables of every `VAR_GLOBAL` block in the list, in order.
    pub variables: Vec<VarDecl>,
}

impl HasVariables for GlobalVariableList {
    fn variables(&self) -> &Vec<VarDecl> {
        &self.variables
    }
}
