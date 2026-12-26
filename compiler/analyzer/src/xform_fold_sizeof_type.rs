//! Replaces `SIZEOF` of a type's name (`SIZEOF(ST_Rec)`, `SIZEOF(LREAL)`) by
//! the type's size in bytes, an integer literal, wherever the program writes
//! it: in an array's bound, in an initializer or in a statement.
//!
//! It runs before every pass that needs a constant's value, so this is the
//! only place that knows a type has a size: to those passes the size is a
//! literal like any other, and each position still asks for the flag it
//! needs (`--allow-constant-type-params` for a bound,
//! `--allow-constant-initializer-expressions` for an initializer). Without
//! `--allow-sizeof` the pass does nothing, and `SIZEOF` is a function that is
//! not declared (P4017).
//!
//! A name means a type only where no variable of that name is in scope: a
//! variable hides a type (`specs/design/variable-binding.md`, section 2).
//! `SIZEOF` of a variable, or of a name that is not a type the program
//! declares, is left as the call it is.
//!
//! A type whose size IronPLC does not compute is reported as not supported,
//! with the part of the type that has no size. [`declared_size`] says which
//! those are, and that the size is the one TwinCAT gives.

use std::convert::Infallible;

use ironplc_dsl::common::*;
use ironplc_dsl::core::Id;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::fold::Fold;
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::textual::*;
use ironplc_parser::options::CompilerOptions;

use crate::constant_folding::make_integer_constant;
use crate::constant_reference::ConstantReference;
use crate::symbol_environment::{ScopeTracker, SymbolEnvironment};
use crate::xform_resolve_symbol_and_function_environment::declared_names;

mod declared_size;

use declared_size::DeclaredSizes;

/// The size recorded for a type that has none here, once that is reported.
/// It lets what surrounds the `SIZEOF` be checked without a second report:
/// `ARRAY[0..SIZEOF(T) - 1]` keeps a valid bound.
const UNKNOWN_SIZE: i128 = 1;

pub(crate) fn apply(
    lib: Library,
    options: &CompilerOptions,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    if !options.allow_sizeof {
        return Ok((lib, vec![]));
    }
    let mut folder = SizeofTypeFolder {
        names: declared_names(&lib),
        sizes: DeclaredSizes::of(&lib, options),
        scope: ScopeTracker::default(),
        diagnostics: vec![],
    };
    let Ok(lib) = folder.fold_library(lib);
    Ok((lib, folder.diagnostics))
}

struct SizeofTypeFolder {
    /// What each scope declares, as a variable hides a type of its name.
    names: SymbolEnvironment,
    sizes: DeclaredSizes,
    scope: ScopeTracker,
    diagnostics: Vec<Diagnostic>,
}

impl SizeofTypeFolder {
    /// The type that `kind` asks the size of, when it is `SIZEOF` of one.
    fn sized_type(&self, kind: &ExprKind) -> Option<TypeName> {
        match sizeof_operand(kind)? {
            ExprKind::TypeName(type_name) => Some(type_name.clone()),
            operand => {
                let ConstantReference::Bare(name) = ConstantReference::of(operand)? else {
                    return None;
                };
                self.is_type(name).then(|| TypeName::from_id(name))
            }
        }
    }

    /// Whether `name`, written in the current scope, means a type.
    fn is_type(&self, name: &Id) -> bool {
        let hidden = self
            .names
            .resolve_variable(name, &self.scope.current())
            .declared()
            .is_some();
        !hidden && self.sizes.declares(name)
    }
}

/// The operand of `kind`, when `kind` is exactly a call of `SIZEOF` with one
/// positional argument, written without a library prefix.
fn sizeof_operand(kind: &ExprKind) -> Option<&ExprKind> {
    let ExprKind::Function(function) = kind else {
        return None;
    };
    if function.qualifier.is_some() || function.name != Id::from("SIZEOF") {
        return None;
    }
    match function.param_assignment.as_slice() {
        [ParamAssignmentKind::PositionalInput(input)] => Some(&input.expr.kind),
        _ => None,
    }
}

impl Fold<Infallible> for SizeofTypeFolder {
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn fold_expr(&mut self, node: Expr) -> Result<Expr, Infallible> {
        let Some(type_name) = self.sized_type(&node.kind) else {
            return node.recurse_fold(self);
        };
        let size = self.sizes.size_of(&type_name).unwrap_or_else(|reason| {
            self.diagnostics.push(Diagnostic::not_supported(Label::span(
                node.span.clone(),
                format!("SIZEOF of {reason}"),
            )));
            UNKNOWN_SIZE
        });
        Ok(Expr {
            kind: ExprKind::Const(make_integer_constant(size, node.span.clone())),
            ..node
        })
    }
}

#[cfg(test)]
mod tests;
