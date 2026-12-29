//! Decides which names are variables of a named global variable list (a
//! TwinCAT `.TcGVL`).
//!
//! Code names such a variable through the list, `GVL.nCount`, or by its name
//! alone, `nCount`, unless the list is `{attribute 'qualified_only'}`. The
//! parser reads the first as the field `nCount` of a variable `GVL`, because
//! it cannot tell a list's name from a variable's, and the second as any
//! other name. This pass records both as the same node, wherever the name is
//! written: a [`ListVariable`] in an expression, as the target of an
//! assignment, or as the instance of a call, and a [`ConstantRef`] with its
//! list in the length of a string or a bound.
//!
//! It runs before every other pass that looks a name up, so this is the only
//! place that knows how a list's variable is written. After it, a name that
//! is not a `ListVariable` is no list's, and no later pass or rule asks
//! which of two spellings it sees, whether a local variable hides the list,
//! or whether the name is ambiguous.
//!
//! A name that could be more than one global variable is P4132 where it is
//! used. It is then recorded as the first of the lists' variables, so that
//! what surrounds it is still checked and the name is reported once.
//!
//! [`names`] says what comes before a list's variable and hides it.

use std::convert::Infallible;

use ironplc_dsl::common::*;
use ironplc_dsl::core::{Id, Located};
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_dsl::fold::Fold;
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::textual::*;

use crate::symbol_environment::ScopeTracker;

mod names;

use names::BareName;
pub(crate) use names::ListNames;

/// Records each reference to a list's variable in `library`, given `names`,
/// the names it declares. A reference already recorded is left as it is, so
/// the pass may run again on what a later pass has turned into expressions.
pub(crate) fn apply(
    library: Library,
    names: &ListNames,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    if names.is_empty() {
        return Ok((library, vec![]));
    }
    let mut resolver = ListVariableResolver {
        names,
        scope: ScopeTracker::default(),
        diagnostics: vec![],
    };
    let Ok(library) = resolver.fold_library(library);
    Ok((library, resolver.diagnostics))
}

struct ListVariableResolver<'a> {
    names: &'a ListNames,
    scope: ScopeTracker,
    diagnostics: Vec<Diagnostic>,
}

impl ListVariableResolver<'_> {
    /// `name`, written alone, as a list's variable when it is one here. The
    /// list's name is at the position of the reference, which does not write
    /// it.
    fn bare(&mut self, name: &Id) -> Option<ListVariable> {
        let list = match self.names.resolve(name, &self.scope.current()) {
            BareName::NotInList => return None,
            BareName::InList(list) => list,
            BareName::Ambiguous(ambiguous) => {
                self.diagnostics.push(ambiguous.diagnostic(name));
                ambiguous.list
            }
        };
        Some(ListVariable::new(
            list.clone().with_position(name.span()),
            name.clone(),
        ))
    }

    /// Whether `name`, written before a period, is a list here.
    fn is_list(&self, name: &Id) -> bool {
        self.names.is_list(name, &self.scope.current())
    }
}

impl Fold<Infallible> for ListVariableResolver<'_> {
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    /// The length of a string, or a bound that is one constant.
    fn fold_constant_ref(&mut self, node: ConstantRef) -> Result<ConstantRef, Infallible> {
        if node.list.is_some() {
            return Ok(node);
        }
        Ok(match self.bare(&node.name) {
            Some(ListVariable { list, name, .. }) => ConstantRef {
                list: Some(list),
                name,
            },
            None => node,
        })
    }

    /// The parser reads the bound `a.b` of a subrange type as the constant `b`
    /// of a list `a`. Where a variable hides the list, it is a field of that
    /// variable. An array's bound is read as an expression from the start.
    fn fold_signed_integer_ref(
        &mut self,
        node: SignedIntegerRef,
    ) -> Result<SignedIntegerRef, Infallible> {
        match node {
            SignedIntegerRef::Constant(constant) => match *constant {
                ConstantRef {
                    list: Some(record),
                    name: field,
                } if self.names.is_hidden_list(&record, &self.scope.current()) => {
                    let record = SymbolicVariableKind::Named(NamedVariable::new(record));
                    let field = SymbolicVariableKind::Structured(StructuredVariable {
                        record: Box::new(record),
                        field,
                    });
                    let expr = Expr::new(ExprKind::Variable(Variable::Symbolic(field)));
                    SignedIntegerRef::Expression(Box::new(expr)).recurse_fold(self)
                }
                constant => SignedIntegerRef::Constant(Box::new(constant)).recurse_fold(self),
            },
            node => node.recurse_fold(self),
        }
    }

    fn fold_expr_kind(&mut self, node: ExprKind) -> Result<ExprKind, Infallible> {
        match node {
            ExprKind::LateBound(late_bound) => Ok(match self.bare(&late_bound.value) {
                Some(in_list) => in_list_expression(in_list),
                None => ExprKind::LateBound(late_bound),
            }),
            node => node.recurse_fold(self),
        }
    }

    /// The value of a member, `(x := nCount)`, which the parser reads as a
    /// name that may also be an enumerated value.
    fn fold_struct_initial_value_assignment_kind(
        &mut self,
        node: StructInitialValueAssignmentKind,
    ) -> Result<StructInitialValueAssignmentKind, Infallible> {
        match node {
            StructInitialValueAssignmentKind::LateBound(late_bound) => {
                Ok(match self.bare(&late_bound.value) {
                    Some(in_list) => StructInitialValueAssignmentKind::Expression(Expr::new(
                        in_list_expression(in_list),
                    )),
                    None => StructInitialValueAssignmentKind::LateBound(late_bound),
                })
            }
            node => node.recurse_fold(self),
        }
    }

    fn fold_symbolic_variable_kind(
        &mut self,
        node: SymbolicVariableKind,
    ) -> Result<SymbolicVariableKind, Infallible> {
        match node {
            // A prefix written before the name stays with it
            // (`xform_resolve_library_prefixes`).
            SymbolicVariableKind::Named(named) => Ok(match self.bare(&named.name) {
                Some(in_list) => SymbolicVariableKind::InList(Box::new(ListVariable {
                    qualifier: named.qualifier,
                    ..in_list
                })),
                None => SymbolicVariableKind::Named(named),
            }),
            SymbolicVariableKind::Structured(StructuredVariable { record, field }) => match *record
            {
                SymbolicVariableKind::Named(NamedVariable { name: list, .. })
                    if self.is_list(&list) =>
                {
                    Ok(SymbolicVariableKind::InList(Box::new(ListVariable::new(
                        list, field,
                    ))))
                }
                record => SymbolicVariableKind::Structured(StructuredVariable {
                    record: Box::new(record),
                    field,
                })
                .recurse_fold(self),
            },
            node => node.recurse_fold(self),
        }
    }

    /// `GVL.timer(...)` is written as a method call is, and calls the
    /// instance `timer` of the list `GVL`.
    fn fold_stmt_kind(&mut self, node: StmtKind) -> Result<StmtKind, Infallible> {
        let StmtKind::MethodCall(call) = node else {
            return node.recurse_fold(self);
        };
        let list = call
            .receiver
            .as_named()
            .filter(|list| self.is_list(list))
            .cloned();
        match list {
            Some(list) => StmtKind::FbCall(FbCall {
                instance: InstancePath {
                    head: PathHead::InList(Box::new(ListVariable::new(list, call.method))),
                    steps: vec![],
                },
                params: call.params,
                position: call.position,
            }),
            None => StmtKind::MethodCall(call),
        }
        .recurse_fold(self)
    }

    /// The instance a call runs on: `GVL.queue` in `GVL.queue.M()`, and
    /// `queue` in `queue.M()`.
    fn fold_instance_path(&mut self, node: InstancePath) -> Result<InstancePath, Infallible> {
        let InstancePath { head, mut steps } = node;
        let head = match head {
            PathHead::Named(name) => match steps.first() {
                Some(PathStep::Field(field)) if self.is_list(&name) => {
                    let in_list = ListVariable::new(name, field.clone());
                    steps.remove(0);
                    PathHead::InList(Box::new(in_list))
                }
                _ => match self.bare(&name) {
                    Some(in_list) => PathHead::InList(Box::new(in_list)),
                    None => PathHead::Named(name),
                },
            },
            head => head,
        };
        InstancePath { head, steps }.recurse_fold(self)
    }
}

/// The value of the list's variable `in_list`.
fn in_list_expression(in_list: ListVariable) -> ExprKind {
    ExprKind::Variable(Variable::Symbolic(SymbolicVariableKind::InList(Box::new(
        in_list,
    ))))
}

#[cfg(test)]
mod tests;
