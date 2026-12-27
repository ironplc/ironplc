//! Decides what `SIZEOF` of a type's name (`SIZEOF(ST_Rec)`,
//! `SIZEOF(LREAL)`) is, wherever the program writes it, and gives the type's
//! size.
//!
//! A name means a type only where no variable of that name is in scope: a
//! variable hides a type (`specs/design/variable-binding.md`, section 2.1).
//! `SIZEOF` of a variable, or of a name that is not a type the program
//! declares, is left as it is.
//!
//! Where a constant is needed, in an array's bound or an initializer, the
//! `SIZEOF` becomes the size, an integer literal. This pass runs before every
//! pass that needs a constant's value, so to those a size is a literal like
//! any other, and each position still asks for the flag it needs
//! (`--allow-constant-type-params`, `--allow-constant-initializer-expressions`).
//!
//! Anywhere else it stays a call, whose operand becomes the type's name
//! ([`ExprKind::TypeName`]), as the parser reads `SIZEOF(LREAL)`. A literal
//! would not do there: it may be stored in a `BOOL` or an enumeration, which
//! the result of `SIZEOF` may not. Lowering asks the [`TypeSizes`] this pass
//! returns for the size, so it is the same as in a constant.
//!
//! A type whose size IronPLC does not compute is reported as not supported,
//! with the part of the type that has no size. [`type_sizes`] says which
//! those are, and that the size is the one TwinCAT gives.
//!
//! Without `--allow-sizeof` the pass does nothing, and `SIZEOF` is a function
//! that is not declared (P4017).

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

mod type_sizes;

use type_sizes::type_declarations;
pub(crate) use type_sizes::{TypeSizes, UnsizedPart};

/// The size recorded for a type that has none here, once that is reported.
/// It lets what surrounds the `SIZEOF` be checked without a second report:
/// `ARRAY[0..SIZEOF(T) - 1]` keeps a valid bound.
const UNKNOWN_SIZE: i128 = 1;

/// Resolves each `SIZEOF` of a type's name in `lib`. Returns with it the
/// sizes of the types it declares, and the problems found.
pub(crate) fn apply(
    lib: Library,
    options: &CompilerOptions,
) -> (Library, TypeSizes, Vec<Diagnostic>) {
    if !options.allow_sizeof {
        return (lib, TypeSizes::default(), vec![]);
    }
    let names = declared_names(&lib);
    let sizes = sizes_of(&lib, &names, options);
    let mut resolver = SizeofTypeResolver::new(&names, &sizes, OnUnsized::Report);
    let Ok(lib) = resolver.fold_library(lib);
    let diagnostics = resolver.diagnostics;
    (lib, sizes, diagnostics)
}

/// The sizes of the types that `lib` declares.
///
/// The bound of a type may use the size of another
/// (`TYPE Buf : ARRAY[1..SIZEOF(ST_Rec)] OF BYTE; END_TYPE`), which has to be
/// replaced before `Buf` has a size. Each round replaces those that the round
/// before gave a size, until none is left that can be.
fn sizes_of(lib: &Library, names: &SymbolEnvironment, options: &CompilerOptions) -> TypeSizes {
    let mut declarations = type_declarations(lib);
    loop {
        let sizes = TypeSizes::of(&declarations, options);
        let mut resolver = SizeofTypeResolver::new(names, &sizes, OnUnsized::Keep);
        let Ok(resolved) = resolver.fold_library(declarations);
        if resolver.replaced == 0 {
            return sizes;
        }
        declarations = resolved;
    }
}

/// What becomes of `SIZEOF` of a type that has no size.
enum OnUnsized {
    /// It stays, as the type may have a size later.
    Keep,
    /// It is reported.
    Report,
}

struct SizeofTypeResolver<'a> {
    /// What each scope declares, as a variable hides a type of its name.
    names: &'a SymbolEnvironment,
    sizes: &'a TypeSizes,
    on_unsized: OnUnsized,
    scope: ScopeTracker,
    /// Whether the fold is where a constant is needed.
    in_constant: bool,
    /// How many `SIZEOF` a literal has replaced.
    replaced: usize,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> SizeofTypeResolver<'a> {
    fn new(names: &'a SymbolEnvironment, sizes: &'a TypeSizes, on_unsized: OnUnsized) -> Self {
        SizeofTypeResolver {
            names,
            sizes,
            on_unsized,
            scope: ScopeTracker::default(),
            in_constant: false,
            replaced: 0,
            diagnostics: vec![],
        }
    }

    /// Runs `fold` on what has to be a constant.
    fn constant<T>(&mut self, fold: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.in_constant, true);
        let folded = fold(self);
        self.in_constant = outer;
        folded
    }

    /// The type that `kind` asks the size of, when it is `SIZEOF` of one.
    fn sized_type(&self, kind: &ExprKind) -> Option<TypeName> {
        let ParamAssignmentKind::PositionalInput(input) = sizeof_argument(kind)? else {
            return None;
        };
        match &input.expr.kind {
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

/// The argument of `kind`, when `kind` is exactly a call of `SIZEOF` with one
/// argument, written without a library prefix.
pub(crate) fn sizeof_argument(kind: &ExprKind) -> Option<&ParamAssignmentKind> {
    let ExprKind::Function(function) = kind else {
        return None;
    };
    if function.qualifier.is_some() || function.name != Id::from("SIZEOF") {
        return None;
    }
    match function.param_assignment.as_slice() {
        [argument] => Some(argument),
        _ => None,
    }
}

impl Fold<Infallible> for SizeofTypeResolver<'_> {
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn fold_signed_integer_ref(
        &mut self,
        node: SignedIntegerRef,
    ) -> Result<SignedIntegerRef, Infallible> {
        self.constant(|resolver| node.recurse_fold(resolver))
    }

    fn fold_simple_expr_initializer(
        &mut self,
        node: SimpleExprInitializer,
    ) -> Result<SimpleExprInitializer, Infallible> {
        self.constant(|resolver| node.recurse_fold(resolver))
    }

    fn fold_string_expr_initializer(
        &mut self,
        node: StringExprInitializer,
    ) -> Result<StringExprInitializer, Infallible> {
        self.constant(|resolver| node.recurse_fold(resolver))
    }

    fn fold_expr(&mut self, node: Expr) -> Result<Expr, Infallible> {
        let Some(type_name) = self.sized_type(&node.kind) else {
            return node.recurse_fold(self);
        };
        let size = match self.sizes.size_of(&type_name) {
            Ok(size) => size,
            Err(reason) => match self.on_unsized {
                OnUnsized::Keep => return Ok(node),
                OnUnsized::Report => {
                    self.diagnostics.push(Diagnostic::not_supported(Label::span(
                        node.span.clone(),
                        format!("SIZEOF of {reason}"),
                    )));
                    UNKNOWN_SIZE
                }
            },
        };
        let kind = if self.in_constant {
            self.replaced += 1;
            ExprKind::Const(make_integer_constant(size, node.span.clone()))
        } else {
            sizeof_type(node.kind, type_name)
        };
        Ok(Expr { kind, ..node })
    }
}

/// `call`, a call of `SIZEOF`, with `type_name` as its operand.
fn sizeof_type(call: ExprKind, type_name: TypeName) -> ExprKind {
    match call {
        ExprKind::Function(function) => ExprKind::Function(Function {
            param_assignment: vec![ParamAssignmentKind::positional(ExprKind::TypeName(
                type_name,
            ))],
            ..function
        }),
        other => other,
    }
}

#[cfg(test)]
mod tests;
