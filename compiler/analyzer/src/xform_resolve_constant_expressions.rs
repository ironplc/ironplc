//! Transform that resolves constant references in type parameters.
//!
//! When a constant identifier is used in place of an integer literal in
//! positions like STRING lengths or array bounds (e.g., `STRING[MY_CONST]`),
//! this pass substitutes the constant's value so downstream analysis sees
//! only concrete integer literals. An array bound may also be a constant
//! expression (`ARRAY[0..N - 1]`), which this pass evaluates the same way.
//!
//! A constant that a named global variable list declares (a TwinCAT
//! `.TcGVL`) is reached through the list's name: `GVL.N` may be an array
//! bound, alone or in an expression (`ARRAY[1..GVL.N]`,
//! `ARRAY[0..GVL.N - 1]`), or a subrange bound (`UINT(0..GVL.N)`). A
//! variable that a POU declares with the list's name hides the list inside
//! that POU, as it does for initializers
//! (`xform_fold_initializer_expressions`). The bare name (`N`) does not
//! reach a list's constant (<https://github.com/ironplc/ironplc/issues/2718>).
//!
//! This is an extension — the IEC 61131-3 standard requires integer
//! literals in these positions. The `--allow-constant-type-params` flag
//! controls whether unresolved references are accepted or rejected.

use std::collections::{HashMap, HashSet};

use ironplc_dsl::common::*;
use ironplc_dsl::core::{Id, Located};
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::fold::Fold;
use ironplc_dsl::textual::*;
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

use crate::constant_folding::{
    fold_error_to_diagnostic, fold_integer_binary, integer_value, FoldError,
};
use crate::constant_reference::ConstantReference;

/// Stored information about an integer constant.
#[derive(Debug, Clone)]
struct ConstantInfo {
    value: u128,
}

/// Collect global and POU-local constant declarations that have integer-compatible
/// types and literal initializers, then fold the AST replacing `IntegerRef::Constant`
/// and `SignedIntegerRef::Constant` with their resolved literal values.
///
/// Global constants are collected upfront and available everywhere. POU-local
/// constants (VAR CONSTANT inside FUNCTION, FUNCTION_BLOCK, or PROGRAM) are
/// scoped — they are only visible within their declaring POU.
///
/// Using a constant reference in a type parameter is an extension. When
/// `options.allow_constant_type_params` is false (strict IEC 61131-3), any such
/// reference is rejected with [`Problem::ConstantTypeParamNotAllowed`] instead
/// of being resolved.
///
/// Best effort: the folded library rides back alongside the diagnostics rather
/// than being discarded. A reference this pass could not resolve is left as
/// `IntegerRef::Constant`/`SignedIntegerRef::Constant`, which is exactly the
/// state reverting would leave *every* reference in -- including the ones that
/// did resolve -- so reverting cannot be the safer option. Downstream handling
/// of an unresolved `Constant` is already defined: `rule_range_limits`
/// skips the node, the array and subrange intermediates report a problem, and
/// codegen is never reached because `ironplc_project::compile` gates it on an
/// empty diagnostic list.
pub fn apply(
    lib: Library,
    options: &CompilerOptions,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    let constants = collect_constants(&lib);
    let in_lists = collect_list_constants(&lib);

    let mut resolver = ConstantResolver {
        constants,
        in_lists,
        declared: HashSet::new(),
        allow_constant_type_params: options.allow_constant_type_params,
        diagnostics: vec![],
    };

    match resolver.fold_library(lib) {
        Ok(result) => Ok((result, resolver.diagnostics)),
        Err(e) => {
            let mut diagnostics = resolver.diagnostics;
            diagnostics.push(e);
            Err(diagnostics)
        }
    }
}

/// Scan the library for global constant declarations with integer values.
fn collect_constants(lib: &Library) -> HashMap<String, ConstantInfo> {
    let mut constants = HashMap::new();

    for element in &lib.elements {
        match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => {
                collect_from_var_decls(decls, &mut constants);
            }
            LibraryElementKind::ConfigurationDeclaration(config) => {
                collect_from_var_decls(&config.global_var, &mut constants);
                for resource in &config.resource_decl {
                    collect_from_var_decls(&resource.global_vars, &mut constants);
                }
            }
            _ => {}
        }
    }

    constants
}

/// Scan the library for the integer constants of each named global variable
/// list, by the list's name and then the constant's name (both upper case).
///
/// A list declared twice under one name keeps the constants of both, the
/// later value winning, as for a repeated top-level constant here.
fn collect_list_constants(lib: &Library) -> HashMap<String, HashMap<String, ConstantInfo>> {
    let mut lists: HashMap<String, HashMap<String, ConstantInfo>> = HashMap::new();
    for element in &lib.elements {
        if let LibraryElementKind::GlobalVariableList(list) = element {
            collect_from_var_decls(
                &list.variables,
                lists
                    .entry(list.name.to_string().to_uppercase())
                    .or_default(),
            );
        }
    }
    lists
}

/// The names (upper case) of the variables that `decls` declares, constant
/// or not.
fn declared_names(decls: &[VarDecl]) -> impl Iterator<Item = String> + '_ {
    decls
        .iter()
        .filter_map(|decl| decl.identifier.symbolic_id())
        .map(|id| id.to_string().to_uppercase())
}

fn collect_from_var_decls(decls: &[VarDecl], constants: &mut HashMap<String, ConstantInfo>) {
    for decl in decls {
        if decl.qualifier != DeclarationQualifier::Constant {
            continue;
        }

        let name = match &decl.identifier {
            VariableIdentifier::Symbol(id) => id.clone(),
            VariableIdentifier::Direct(d) => match &d.name {
                Some(name) => name.clone(),
                None => continue,
            },
        };

        // Check if the type is integer-compatible and has an integer initializer
        if let Some(value) = extract_integer_value(&decl.initializer) {
            constants.insert(name.to_string().to_uppercase(), ConstantInfo { value });
        }
    }
}

/// Extract an integer value from an initializer, if it has one.
fn extract_integer_value(init: &InitialValueAssignmentKind) -> Option<u128> {
    match init {
        InitialValueAssignmentKind::Simple(simple) => {
            // Check that the type is integer-compatible
            let is_integer = ElementaryTypeName::try_from(&simple.type_name.id)
                .map(|t| t.is_integer())
                .unwrap_or(false);
            if !is_integer {
                return None;
            }

            match &simple.initial_value {
                Some(ConstantKind::IntegerLiteral(lit)) => {
                    if lit.value.is_neg {
                        // Negative values can't be used for string lengths or array sizes
                        // but we'll store them anyway for array lower bounds
                        None
                    } else {
                        Some(lit.value.value.value)
                    }
                }
                _ => None,
            }
        }
        _ => None,
    }
}

struct ConstantResolver {
    constants: HashMap<String, ConstantInfo>,
    /// The integer constants of each named global variable list, by list
    /// name and then constant name.
    in_lists: HashMap<String, HashMap<String, ConstantInfo>>,
    /// The variables the POU being folded declares. One with a list's name
    /// hides the list there.
    declared: HashSet<String>,
    /// Whether the `--allow-constant-type-params` extension is enabled.
    /// When false, a constant reference in a type parameter is rejected outright
    /// (P4029) rather than resolved.
    allow_constant_type_params: bool,
    diagnostics: Vec<Diagnostic>,
}

impl ConstantResolver {
    /// Records a P4029 diagnostic for a constant reference that appears in a type
    /// parameter while the extension is disabled. Returns `true` when the
    /// reference was rejected (flag off), so callers skip resolution.
    fn reject_if_not_allowed(&mut self, id: &Id) -> bool {
        if self.allow_constant_type_params {
            return false;
        }
        self.diagnostics.push(
            Diagnostic::problem(
                Problem::ConstantTypeParamNotAllowed,
                Label::span(id.span(), format!("Constant '{id}' used in type parameter")),
            )
            .with_help(
                "Use an integer literal in the type parameter, or enable the \
                 --allow-constant-type-params extension.",
            ),
        );
        true
    }

    /// Evaluates an array bound written as a constant expression (`N - 1`).
    ///
    /// The operands are integer literals and the integer constants this pass
    /// collected (with the same POU scoping as a bound that is a bare name);
    /// the operators are `+`, `-`, `*` and unary minus, with parentheses.
    /// Those are the operators TwinCAT (XAE 4024.66) has been confirmed to
    /// accept in a bound; `/`, `MOD` and `**` have not been, so they are
    /// rejected rather than accepted on IronPLC's own authority (ADR-0036).
    /// Anything else does not reduce to a constant.
    fn evaluate_bound(&self, expr: &Expr) -> Result<i128, Diagnostic> {
        if let Some(reference) = ConstantReference::of(&expr.kind) {
            return self.reference_value(&reference, expr);
        }
        match &expr.kind {
            ExprKind::Const(ConstantKind::IntegerLiteral(lit)) => Ok(integer_value(lit)),
            ExprKind::Expression(inner) => self.evaluate_bound(inner),
            ExprKind::UnaryOp(unary) if unary.op == UnaryOp::Neg => {
                let value = self.evaluate_bound(&unary.term)?;
                value
                    .checked_neg()
                    .ok_or_else(|| fold_error_to_diagnostic(FoldError::Overflow, expr.span()))
            }
            ExprKind::BinaryOp(binary) => match binary.op {
                Operator::Add | Operator::Sub | Operator::Mul => {
                    let left = self.evaluate_bound(&binary.left)?;
                    let right = self.evaluate_bound(&binary.right)?;
                    fold_integer_binary(&binary.op, left, right)
                        .map_err(|e| fold_error_to_diagnostic(e, expr.span()))
                }
                Operator::Div | Operator::Mod | Operator::Pow => Err(Diagnostic::problem(
                    Problem::ArrayBoundNotConstantExpression,
                    Label::span(
                        expr.span(),
                        format!("Operator {} is not accepted in an array bound", binary.op),
                    ),
                )),
            },
            _ => Err(not_constant_bound(expr)),
        }
    }

    /// The value of the constant that `reference` (written as `expr`) names,
    /// or P4030 saying why it names none.
    fn reference_value(
        &self,
        reference: &ConstantReference,
        expr: &Expr,
    ) -> Result<i128, Diagnostic> {
        let (list, name) = match reference {
            ConstantReference::Bare(id) => return self.constant_value(id),
            ConstantReference::InList { list, name } => (*list, *name),
        };
        let list_key = list.to_string().to_uppercase();
        let message = if self.declared.contains(&list_key) {
            format!("'{list}' is a variable here, not a global variable list")
        } else {
            match self.in_lists.get(&list_key) {
                None => format!("Global variable list '{list}' is not defined"),
                Some(constants) => match constants.get(&name.to_string().to_uppercase()) {
                    Some(info) => return Ok(info.value as i128),
                    None => format!(
                        "Global variable list '{list}' declares no integer constant '{name}'"
                    ),
                },
            }
        };
        Err(Diagnostic::problem(
            Problem::UndefinedConstantReference,
            Label::span(expr.span(), message),
        ))
    }

    /// The value of a collected integer constant, or P4030 for a name that
    /// is not one.
    fn constant_value(&self, id: &Id) -> Result<i128, Diagnostic> {
        match self.constants.get(&id.to_string().to_uppercase()) {
            Some(info) => Ok(info.value as i128),
            None => Err(Diagnostic::problem(
                Problem::UndefinedConstantReference,
                Label::span(id.span(), format!("Constant '{id}' is not defined")),
            )),
        }
    }
}

fn not_constant_bound(expr: &Expr) -> Diagnostic {
    Diagnostic::problem(
        Problem::ArrayBoundNotConstantExpression,
        Label::span(
            expr.span(),
            "Array bound is not an integer constant expression",
        ),
    )
}

impl<E> Fold<E> for ConstantResolver {
    fn fold_integer_ref(&mut self, node: IntegerRef) -> Result<IntegerRef, E> {
        match node {
            IntegerRef::Literal(_) => Ok(node),
            IntegerRef::Constant(ref id) => {
                if self.reject_if_not_allowed(id) {
                    return Ok(node);
                }
                let name = id.to_string().to_uppercase();
                match self.constants.get(&name) {
                    Some(info) => Ok(IntegerRef::Literal(Integer {
                        value: info.value,
                        span: id.span(),
                    })),
                    None => {
                        self.diagnostics.push(Diagnostic::problem(
                            Problem::UndefinedConstantReference,
                            Label::span(id.span(), format!("Constant '{}' is not defined", id)),
                        ));
                        // Return the node as-is; the diagnostic will cause an error
                        Ok(node)
                    }
                }
            }
        }
    }

    fn fold_signed_integer_ref(&mut self, node: SignedIntegerRef) -> Result<SignedIntegerRef, E> {
        match node {
            SignedIntegerRef::Literal(_) => Ok(node),
            SignedIntegerRef::Constant(ref id) => {
                if self.reject_if_not_allowed(id) {
                    return Ok(node);
                }
                let name = id.to_string().to_uppercase();
                match self.constants.get(&name) {
                    Some(info) => Ok(SignedIntegerRef::Literal(SignedInteger {
                        value: Integer {
                            value: info.value,
                            span: id.span(),
                        },
                        is_neg: false,
                    })),
                    None => {
                        self.diagnostics.push(Diagnostic::problem(
                            Problem::UndefinedConstantReference,
                            Label::span(id.span(), format!("Constant '{}' is not defined", id)),
                        ));
                        Ok(node)
                    }
                }
            }
            SignedIntegerRef::Expression(ref expr) => {
                if !self.allow_constant_type_params {
                    let label = match ConstantReference::of(&expr.kind) {
                        Some(ConstantReference::InList { list, name }) => {
                            format!("Constant '{list}.{name}' used in type parameter")
                        }
                        _ => "Constant expression used as an array bound".to_owned(),
                    };
                    self.diagnostics.push(
                        Diagnostic::problem(
                            Problem::ConstantTypeParamNotAllowed,
                            Label::span(expr.span(), label),
                        )
                        .with_help(
                            "Use an integer literal as the bound, or enable the \
                             --allow-constant-type-params extension.",
                        ),
                    );
                    return Ok(node);
                }
                match self.evaluate_bound(expr) {
                    Ok(value) => {
                        let span = expr.span();
                        Ok(SignedIntegerRef::Literal(SignedInteger {
                            value: Integer {
                                value: value.unsigned_abs(),
                                span,
                            },
                            is_neg: value < 0,
                        }))
                    }
                    Err(diagnostic) => {
                        self.diagnostics.push(diagnostic);
                        Ok(node)
                    }
                }
            }
        }
    }

    fn fold_function_block_declaration(
        &mut self,
        node: FunctionBlockDeclaration,
    ) -> Result<FunctionBlockDeclaration, E> {
        let saved = (self.constants.clone(), self.declared.clone());
        collect_from_var_decls(&node.variables, &mut self.constants);
        self.declared.extend(declared_names(&node.variables));
        let result = node.recurse_fold(self);
        (self.constants, self.declared) = saved;
        result
    }

    fn fold_function_declaration(
        &mut self,
        node: FunctionDeclaration,
    ) -> Result<FunctionDeclaration, E> {
        let saved = (self.constants.clone(), self.declared.clone());
        collect_from_var_decls(&node.variables, &mut self.constants);
        self.declared.extend(declared_names(&node.variables));
        let result = node.recurse_fold(self);
        (self.constants, self.declared) = saved;
        result
    }

    fn fold_program_declaration(
        &mut self,
        node: ProgramDeclaration,
    ) -> Result<ProgramDeclaration, E> {
        let saved = (self.constants.clone(), self.declared.clone());
        collect_from_var_decls(&node.variables, &mut self.constants);
        self.declared.extend(declared_names(&node.variables));
        let result = node.recurse_fold(self);
        (self.constants, self.declared) = saved;
        result
    }
}

#[cfg(test)]
mod bound_expression_tests;

#[cfg(test)]
mod global_variable_list_tests;

#[cfg(test)]
mod tests;
