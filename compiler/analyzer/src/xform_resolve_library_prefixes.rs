//! Decides which dotted names are a global variable written with the library
//! that declares it (`Tc2_System.PI`, `STRING(Tc2_System.MAX_STRING_LENGTH)`).
//!
//! TwinCAT, and likely CODESYS, let a global variable carry the library it
//! comes from, as a type name and a function call may. The parser reads
//! `Lib.C` as the field `C` of a variable `Lib`, because it cannot tell a
//! library's name from a variable's, and reads `UINT(0..Lib.C)` as the
//! constant `C` of a list `Lib`. This pass records `Lib.C` as the variable
//! `C` carrying the prefix `Lib` ([`NamedVariable::qualifier`]) when nothing
//! in scope declares the name `Lib` and `C` is a global variable that code
//! may write by its name alone. This is the order a prefix on a call follows
//! (`xform_resolve_late_bound_expr_kind`): local variables, then global
//! variables, then the names of POUs, types and lists, and the namespaces of
//! libraries last, so a name in scope keeps its meaning.
//!
//! The name stays flat: the prefix takes no part in finding the variable,
//! and every later pass sees the variable `C`. A constant written so is a
//! constant wherever `C` is one, the length of a string included.
//!
//! The prefix is checked here, where it is recorded, because a constant in a
//! string length, a bound or an initializer becomes a literal long before
//! the rules run. Without `--allow-qualified-names` it is P4146. It must name,
//! ignoring case, a library or project whose files declare a variable `C`
//! (P2055), and not the one the reference is written in (P2056), as a prefix
//! on a type name or a call must (`rule_qualified_name_library`).
//!
//! It runs before `xform_resolve_list_variables`, which records `C` as a
//! list's variable, with its prefix, when a list declares it. A prefix of
//! more than one level (`SysDir.CmpErrors.Errors.ERR_OK`) is not recorded
//! here (#2764).
//!
//! See *A prefix on a global variable* in
//! `specs/design/compatibility-libraries.md`.

use std::convert::Infallible;

use ironplc_dsl::common::*;
use ironplc_dsl::core::Id;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::fold::Fold;
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::textual::*;
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

use crate::symbol_environment::ScopeTracker;
use crate::xform_resolve_list_variables::ListNames;

/// Records each global variable written with a library prefix in `library`,
/// given `names`, the names it declares, and reports each prefix that is not
/// accepted. A reference already recorded is left as it is, and is not
/// reported again, so the pass may run again on what a later pass has turned
/// into expressions.
pub(crate) fn apply(
    library: Library,
    names: &ListNames,
    options: &CompilerOptions,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut resolver = LibraryPrefixResolver {
        names,
        allow_qualified_names: options.allow_qualified_names,
        scope: ScopeTracker::default(),
        diagnostics: vec![],
    };
    let Ok(library) = resolver.fold_library(library);
    Ok((library, resolver.diagnostics))
}

struct LibraryPrefixResolver<'a> {
    names: &'a ListNames,
    allow_qualified_names: bool,
    scope: ScopeTracker,
    diagnostics: Vec<Diagnostic>,
}

impl LibraryPrefixResolver<'_> {
    /// `name` with the library prefix `prefix`, when `prefix.name` written
    /// here is a global variable with a library prefix. The prefix is
    /// checked.
    fn prefixed(&mut self, prefix: &Id, name: &Id) -> Option<NamedVariable> {
        let scope = self.scope.current();
        if !self.names.is_undeclared(prefix, &scope) || !self.names.is_global_variable(name) {
            return None;
        }
        self.check(prefix, name);
        Some(NamedVariable {
            qualifier: Some(Box::new(prefix.clone())),
            name: name.clone(),
        })
    }

    /// Reports `prefix`, written before the global variable `name`, unless
    /// the flag allows it, it names a library that declares `name`, and that
    /// library is not the one it is written in.
    fn check(&mut self, prefix: &Id, name: &Id) {
        if !self.allow_qualified_names {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::QualifiedVariableNameNotAllowed,
                    Label::span(prefix.span.clone(), "Library prefix"),
                )
                .with_context_id("variable", name),
            );
            return;
        }
        let libraries = self.names.declaring_libraries(name);
        if !libraries.contains(&Some(prefix)) {
            let declaring = libraries.into_iter().flatten().next();
            let label = match declaring {
                Some(_) => "Not the library that declares the variable",
                None => "No library declares the variable",
            };
            let mut diagnostic = Diagnostic::problem(
                Problem::QualifiedVariableNameLibraryMismatch,
                Label::span(prefix.span.clone(), label),
            )
            .with_context_id("prefix", prefix)
            .with_context_id("variable", name);
            if let Some(library) = declaring {
                diagnostic = diagnostic.with_context_id("library", library);
            }
            self.diagnostics.push(diagnostic);
        } else if self.names.library_of(&prefix.span.file_id) == Some(prefix) {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::QualifiedVariableNameOwnLibrary,
                    Label::span(prefix.span.clone(), "The library this file belongs to"),
                )
                .with_context_id("prefix", prefix)
                .with_context_id("variable", name),
            );
        }
    }
}

impl Fold<Infallible> for LibraryPrefixResolver<'_> {
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    /// The bound of a subrange type, which the parser reads as the constant
    /// of a list when it is written `Lib.C`. A global variable with a prefix
    /// is an expression, as a bound that is a field of a variable is
    /// (`xform_resolve_list_variables`).
    fn fold_signed_integer_ref(
        &mut self,
        node: SignedIntegerRef,
    ) -> Result<SignedIntegerRef, Infallible> {
        if let SignedIntegerRef::Constant(constant) = &node {
            if let Some(prefix) = &constant.list {
                if let Some(named) = self.prefixed(prefix, &constant.name) {
                    let kind =
                        ExprKind::Variable(Variable::Symbolic(SymbolicVariableKind::Named(named)));
                    return Ok(SignedIntegerRef::Expression(Box::new(Expr::new(kind))));
                }
            }
        }
        node.recurse_fold(self)
    }

    fn fold_symbolic_variable_kind(
        &mut self,
        node: SymbolicVariableKind,
    ) -> Result<SymbolicVariableKind, Infallible> {
        if let SymbolicVariableKind::Structured(StructuredVariable { record, field }) = &node {
            if let SymbolicVariableKind::Named(NamedVariable {
                qualifier: None,
                name: prefix,
            }) = record.as_ref()
            {
                if let Some(named) = self.prefixed(prefix, field) {
                    return Ok(SymbolicVariableKind::Named(named));
                }
            }
        }
        node.recurse_fold(self)
    }
}

#[cfg(test)]
mod tests;
