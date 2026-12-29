//! Transformation rule that decides what a bare identifier, or a name with a
//! period in it, in an expression is: a variable or an enumerated value.
//!
//! The parser cannot tell `x := g;` (a variable) from `x := RUNNING;` (an
//! enumerated value), so it records the right-hand side as
//! `ExprKind::LateBound`. This pass decides, once, after the symbol
//! environment exists, with one rule:
//!
//! 1. If the symbol environment resolves the name to a variable the current
//!    scope may use ([`SymbolEnvironment::resolve_variable`]: searching
//!    outward, then the `EXTENDS` chain, then the globals), it is a variable.
//!    A variable in scope hides an enumerated value of the same name. A
//!    global the scope does not reach, because no `VAR_EXTERNAL` declares it
//!    and the dialect does not let a body use globals directly, hides
//!    nothing.
//! 2. Otherwise, if the name is a known enumeration value, it is an
//!    `EnumeratedValue` with no type name. The expression type pass gives it
//!    its type from the context it is used in.
//! 3. Otherwise it is a variable, so the undeclared-variable rule reports it.
//!
//! The same rule decides a bare identifier used as a structure or function
//! block member initializer, `(x := g)`.
//!
//! TwinCAT and CODESYS write a qualified enumerated value `Type.value`, or
//! `Lib.Type.value` with the library that declares the type. In an
//! expression the parser reads it as a field of a variable, as it reads
//! `fb.output` or `GVL.limit`. It is an enumerated value when the name
//! before the first period is not a variable the current scope may use and
//! `Type` is an enumeration (an alias of one included). Otherwise it stays a
//! variable. The value records the spelling (`EnumeratedValue::dotted`), so
//! `rule_dotted_enum_value_allowed` reports it without
//! `--allow-dotted-enum-value`, as it reports the spelling everywhere else.
//!
//! TwinCAT and CODESYS also write a function call with the library that
//! declares the function, `Lib.F(args)`. The parser reads it as a method
//! call, as it reads `instance.Method(args)`. It is a call of the function
//! `F` when nothing in scope declares the name `Lib` and `F` is a function.
//! This follows TwinCAT's search order for the first name of a dotted name:
//! local variables, then global variables, then the names of function
//! blocks, types and programs, and the namespaces of libraries last. So a
//! variable, instance or type named `Lib` keeps the call a method call. The
//! call records the prefix (`Function::qualifier`), so
//! `rule_qualified_name_allowed` reports it without `--allow-qualified-names`
//! and `rule_qualified_name_library` checks that it names the library that
//! declares the function. A function's name stays flat: the prefix takes no
//! part in finding it.
//!
//! The same rule decides what a call statement `F(args);` is. It is written
//! as a function block invocation is, so the parser reads it as an
//! `FbCall`. When `F` is a variable the current scope may use, it stays one:
//! a variable hides a function of the same name. Otherwise, when `F` is a
//! function, the statement calls the function and discards its result
//! (`StmtKind::FunctionCall`), which `rule_function_call_statement_allowed`
//! reports without `--allow-function-call-statement`. Otherwise it stays an
//! `FbCall`, which the function block invocation rule reports.
//!
//! The variable of a named global variable list (a TwinCAT `.TcGVL`) is no
//! question here: `xform_resolve_list_variables` has already recorded each
//! reference to one.
//!
//! A call statement written with a library prefix, `Lib.F(args);`, is
//! written as a method call statement is, so the parser reads it as a
//! `StmtKind::MethodCall`. It is decided as `Lib.F(args)` in an expression
//! is: when nothing in scope declares the name `Lib` and `F` is a function,
//! the statement calls the function and discards its result
//! (`StmtKind::FunctionCall`), recording the prefix. Both rules above then
//! report it: the prefix without `--allow-qualified-names`, the statement
//! without `--allow-function-call-statement`.
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::fold::Fold;
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::textual::*;
use ironplc_dsl::{
    common::*,
    core::{Id, Located},
};
use std::collections::HashSet;

use crate::function_environment::FunctionEnvironment;
use crate::symbol_environment::{Resolution, ScopeTracker, SymbolEnvironment};
use crate::type_environment::TypeEnvironment;

pub fn apply(
    lib: Library,
    symbols: &SymbolEnvironment,
    types: &TypeEnvironment,
    functions: &FunctionEnvironment,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    let enum_values = collect_enum_values(&lib);

    let mut resolver = LateBoundResolver {
        symbols,
        types,
        functions,
        scope: ScopeTracker::default(),
        enum_values,
    };
    let result = resolver.fold_library(lib).map_err(|e| vec![e])?;

    Ok((result, Vec::new()))
}

/// Pre-scans the library to collect all known enumeration value names.
///
/// This enables resolving unqualified enum values (e.g., `RUNNING`) in
/// expression contexts where no enum type context is available, such as
/// comparisons (`State = RUNNING`) or boolean expressions.
///
/// The members of an inline enumeration (`state : (IDLE, RUNNING)`) are
/// collected from the variables of a program, function, function block or
/// method.
fn collect_enum_values(lib: &Library) -> HashSet<Id> {
    let mut values = HashSet::new();

    for element in &lib.elements {
        match element {
            LibraryElementKind::DataTypeDeclaration(DataTypeDeclarationKind::Enumeration(decl)) => {
                if let SpecificationKind::Inline(spec) = &decl.spec_init.spec {
                    for v in &spec.values {
                        values.insert(v.value.clone());
                    }
                }
            }
            LibraryElementKind::FunctionBlockDeclaration(fb) => {
                collect_enum_values_from_vars(&fb.variables, &mut values);
                for method in &fb.methods {
                    collect_enum_values_from_vars(&method.variables, &mut values);
                }
            }
            LibraryElementKind::ProgramDeclaration(prog) => {
                collect_enum_values_from_vars(&prog.variables, &mut values);
            }
            LibraryElementKind::FunctionDeclaration(func) => {
                collect_enum_values_from_vars(&func.variables, &mut values);
            }
            _ => {}
        }
    }

    values
}

fn collect_enum_values_from_vars(variables: &[VarDecl], values: &mut HashSet<Id>) {
    for var in variables {
        if let InitialValueAssignmentKind::EnumeratedValues(init) = &var.initializer {
            for v in &init.values {
                values.insert(v.value.clone());
            }
        }
    }
}

struct LateBoundResolver<'a> {
    symbols: &'a SymbolEnvironment,
    types: &'a TypeEnvironment,
    functions: &'a FunctionEnvironment,
    scope: ScopeTracker,
    // Known enumeration value names collected from type declarations
    enum_values: HashSet<Id>,
}

impl LateBoundResolver<'_> {
    /// Whether `name` names a variable the current scope may use.
    fn is_variable_in_scope(&self, name: &Id) -> bool {
        matches!(
            self.symbols.resolve_variable(name, &self.scope.current()),
            Resolution::Variable { .. }
        )
    }

    /// Resolves a late-bound identifier as either an enum value or variable.
    fn resolve_late_bound(&self, value: Id) -> ExprKind {
        if !self.is_variable_in_scope(&value) && self.enum_values.contains(&value) {
            ExprKind::EnumeratedValue(EnumeratedValue {
                type_name: None,
                value,
                dotted: false,
                explicit_value: None,
            })
        } else {
            ExprKind::Variable(Variable::Symbolic(SymbolicVariableKind::Named(
                NamedVariable::new(value),
            )))
        }
    }

    /// The enumerated value `variable` names when it is written `Type.value`
    /// or `Lib.Type.value`, the name before the first period is not a
    /// variable in scope, and `Type` is an enumeration.
    fn dotted_enumerated_value(&self, variable: &Variable) -> Option<EnumeratedValue> {
        let Variable::Symbolic(SymbolicVariableKind::Structured(StructuredVariable {
            record,
            field: value,
        })) = variable
        else {
            return None;
        };
        let (first, type_name) = match record.as_ref() {
            SymbolicVariableKind::Named(NamedVariable { name, .. }) => {
                (name, TypeName::from_id(name))
            }
            SymbolicVariableKind::Structured(StructuredVariable { record, field }) => {
                let SymbolicVariableKind::Named(NamedVariable { name: library, .. }) =
                    record.as_ref()
                else {
                    return None;
                };
                (
                    library,
                    TypeName::prefixed(vec![library.clone()], field.clone()),
                )
            }
            _ => return None,
        };
        if self.is_variable_in_scope(first) || !self.types.is_enumeration(&type_name) {
            return None;
        }
        Some(EnumeratedValue {
            type_name: Some(type_name),
            value: value.clone(),
            dotted: true,
            explicit_value: None,
        })
    }

    /// `call` as the call of a function with a library prefix, when it is
    /// written `Lib.F(args)`, nothing in scope declares the name `Lib`, and
    /// `F` is a function. Otherwise `call` is given back: it stays a method
    /// call.
    fn library_function_call(&self, call: MethodCall) -> Result<Function, MethodCall> {
        let Some(prefix) = call.receiver.as_named() else {
            return Err(call);
        };
        let undeclared = matches!(
            self.symbols.resolve_variable(prefix, &self.scope.current()),
            Resolution::Undeclared
        );
        if !undeclared || !self.functions.contains(&call.method) {
            return Err(call);
        }
        Ok(Function {
            qualifier: Some(prefix.clone()),
            name: call.method,
            param_assignment: call.params,
        })
    }
}

impl Fold<Diagnostic> for LateBoundResolver<'_> {
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Diagnostic> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    /// Resolves a bare identifier used as a structure or function-block
    /// member initializer value.
    ///
    /// `(x := g)` is one token in a position that accepts both an enumerated
    /// value and a variable reference, so the parser records it as
    /// `LateBound` rather than guessing. It is decided by the same rule as
    /// every other bare identifier.
    ///
    /// A variable reference becomes an `Expression` -- a value read at
    /// instantiation time, gated by `--allow-struct-initializer-expressions`
    /// (P4043). Anything else is an enumerated value, standard syntax that
    /// the gate must never see.
    fn fold_struct_initial_value_assignment_kind(
        &mut self,
        node: StructInitialValueAssignmentKind,
    ) -> Result<StructInitialValueAssignmentKind, Diagnostic> {
        match node {
            StructInitialValueAssignmentKind::LateBound(late_bound) => {
                Ok(match self.resolve_late_bound(late_bound.value) {
                    ExprKind::EnumeratedValue(value) => {
                        StructInitialValueAssignmentKind::EnumeratedValue(value)
                    }
                    resolved => StructInitialValueAssignmentKind::Expression(Expr::new(resolved)),
                })
            }
            // `(c := Type.value)` is read as an expression, which a dotted
            // enumerated value is not: it is a value of the member's
            // enumeration, checked as `(c := Type#value)` is.
            StructInitialValueAssignmentKind::Expression(expr) => {
                if let ExprKind::Variable(variable) = &expr.kind {
                    if let Some(value) = self.dotted_enumerated_value(variable) {
                        return Ok(StructInitialValueAssignmentKind::EnumeratedValue(value));
                    }
                }
                StructInitialValueAssignmentKind::Expression(expr).recurse_fold(self)
            }
            node => node.recurse_fold(self),
        }
    }

    fn fold_assignment(&mut self, node: Assignment) -> Result<Assignment, Diagnostic> {
        // A bare THIS^/SUPER^ is the target: it has no type of its own and is
        // not a value IronPLC supports. Report it, so the construct is not
        // silently accepted. A member (THIS^.x) is a structured variable.
        if let Variable::Symbolic(SymbolicVariableKind::SelfRef(self_ref)) = &node.target {
            return Err(Diagnostic::not_implemented(Label::span(
                self_ref.span(),
                format!(
                    "{} used as a value on its own is recognized but not yet supported by IronPLC",
                    self_ref.kind.spelling()
                ),
            )));
        }
        node.recurse_fold(self)
    }

    fn fold_stmt_kind(&mut self, node: StmtKind) -> Result<StmtKind, Diagnostic> {
        match node {
            // Only a name alone can name a function.
            StmtKind::FbCall(FbCall {
                instance:
                    InstancePath {
                        head: PathHead::Named(name),
                        steps,
                    },
                params,
                position,
            }) if steps.is_empty()
                && !self.is_variable_in_scope(&name)
                && self.functions.contains(&name) =>
            {
                StmtKind::FunctionCall(FunctionCallStatement {
                    call: Function::new(name, params),
                    position,
                })
                .recurse_fold(self)
            }
            // The arguments may hold calls of their own, so they are
            // resolved first.
            StmtKind::MethodCall(call) => {
                let call = self.fold_method_call(call)?;
                let position = call.position.clone();
                Ok(match self.library_function_call(call) {
                    Ok(call) => StmtKind::FunctionCall(FunctionCallStatement { call, position }),
                    Err(call) => StmtKind::MethodCall(call),
                })
            }
            other => other.recurse_fold(self),
        }
    }

    fn fold_expr_kind(&mut self, node: ExprKind) -> Result<ExprKind, Diagnostic> {
        match node {
            ExprKind::LateBound(late_bound) => Ok(self.resolve_late_bound(late_bound.value)),
            ExprKind::Variable(variable) => match self.dotted_enumerated_value(&variable) {
                Some(value) => Ok(ExprKind::EnumeratedValue(value)),
                None => ExprKind::Variable(variable).recurse_fold(self),
            },
            // The arguments may hold calls of their own, so they are
            // resolved first.
            ExprKind::MethodCall(call) => {
                let call = self.fold_method_call(call)?;
                Ok(self
                    .library_function_call(call)
                    .map_or_else(ExprKind::MethodCall, ExprKind::Function))
            }
            other => other.recurse_fold(self),
        }
    }
}

#[cfg(test)]
mod call_statement_tests;

#[cfg(test)]
mod qualified_call_statement_tests;

#[cfg(test)]
mod tests;
