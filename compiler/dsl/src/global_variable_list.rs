//! Provides the definition of a named global variable list (extension).
//!
//! See ADR-0070.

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
/// the list's scope, which no other declaration is nested in.
///
/// [`LibraryElementKind::GlobalVarDeclarations`]:
///     crate::common::LibraryElementKind::GlobalVarDeclarations
#[derive(Clone, Debug, PartialEq, Recurse)]
#[recurse(scope)]
pub struct GlobalVariableList {
    /// The list's name. TwinCAT keeps it outside the declaration text, in
    /// the object's `Name` attribute.
    pub name: Id,
    /// The variables of every `VAR_GLOBAL` block in the list, in order.
    pub variables: Vec<VarDecl>,
}

impl HasVariables for GlobalVariableList {
    fn variables(&self) -> &Vec<VarDecl> {
        &self.variables
    }
}
