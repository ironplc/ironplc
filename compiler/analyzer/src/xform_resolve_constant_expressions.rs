//! Transform that resolves constant references in type parameters.
//!
//! When a constant identifier is used in place of an integer literal in
//! positions like STRING lengths or array bounds (e.g., `STRING[MY_CONST]`),
//! this pass substitutes the constant's value so downstream analysis sees
//! only concrete integer literals. An array bound may also be a constant
//! expression (`ARRAY[0..N - 1]`), which this pass evaluates the same way,
//! and so may a string length (`STRING[N * 2]`), under a flag of its own,
//! `--allow-string-length-expression`.
//!
//! This is an extension — the IEC 61131-3 standard requires integer
//! literals in these positions. The `--allow-constant-type-params` flag
//! controls whether unresolved references are accepted or rejected.
//!
//! The constant may be one that a TwinCAT global variable list (GVL, a
//! `.TcGVL`) declares: `ARRAY[0..GVL.cLimit] OF INT`,
//! `ARRAY[0..GVL.cLimit - 1] OF INT`, `UINT(1..GVL.cLimit)`.
//! `xform_resolve_list_variables` has decided by then which names are a
//! GVL's.

use std::collections::HashMap;

use ironplc_dsl::common::*;
use ironplc_dsl::core::{Id, Located, SourceSpan};
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::fold::Fold;
use ironplc_dsl::scope::ScopeNode;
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
/// constants (VAR CONSTANT inside FUNCTION, FUNCTION_BLOCK, PROGRAM or
/// METHOD) are scoped — they are only visible within their declaring POU,
/// and a method also sees those of the POU that declares it.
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
    let in_gvls = collect_gvl_constants(&lib);

    let mut resolver = ConstantResolver {
        constants,
        in_gvls,
        scopes: vec![],
        allow_constant_type_params: options.allow_constant_type_params,
        allow_string_length_expression: options.allow_string_length_expression,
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

/// Scan the library for the integer constants of each global variable list
/// (GVL), by the GVL's name. A GVL declared twice under one name keeps the
/// constants of both.
fn collect_gvl_constants(lib: &Library) -> HashMap<String, HashMap<String, ConstantInfo>> {
    let mut gvls: HashMap<String, HashMap<String, ConstantInfo>> = HashMap::new();
    for element in &lib.elements {
        if let LibraryElementKind::GlobalVariableList(gvl) = element {
            let constants = gvls.entry(gvl.name.to_string().to_uppercase()).or_default();
            collect_from_var_decls(&gvl.variables, constants);
        }
    }
    gvls
}

fn collect_from_var_decls<'a>(
    decls: impl IntoIterator<Item = &'a VarDecl>,
    constants: &mut HashMap<String, ConstantInfo>,
) {
    for decl in decls {
        if !decl.is_compile_time_constant() {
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

/// What an expression in a type parameter gives, which decides the operands
/// it may have and the problem that reports one it may not.
#[derive(Clone, Copy, PartialEq)]
enum Parameter {
    ArrayBound,
    StringLength,
}

impl Parameter {
    fn describe(self) -> &'static str {
        match self {
            Parameter::ArrayBound => "an array bound",
            Parameter::StringLength => "a string length",
        }
    }

    /// The problem of an expression that is not a constant one the
    /// parameter accepts.
    fn not_constant(self) -> Problem {
        match self {
            Parameter::ArrayBound => Problem::ArrayBoundNotConstantExpression,
            Parameter::StringLength => Problem::StringLengthNotConstantExpression,
        }
    }

    fn not_constant_at(self, expr: &Expr) -> Diagnostic {
        Diagnostic::problem(
            self.not_constant(),
            Label::span(
                expr.span(),
                format!(
                    "Not an integer constant expression {} accepts",
                    self.describe()
                ),
            ),
        )
    }
}

struct ConstantResolver {
    constants: HashMap<String, ConstantInfo>,
    /// The constants of each global variable list (GVL), by the GVL's name.
    in_gvls: HashMap<String, HashMap<String, ConstantInfo>>,
    /// The constants known outside each scope the fold is inside, restored
    /// when the fold leaves it, innermost last.
    scopes: Vec<HashMap<String, ConstantInfo>>,
    /// Whether the `--allow-constant-type-params` extension is enabled.
    /// When false, a constant reference in a type parameter is rejected outright
    /// (P4029) rather than resolved.
    allow_constant_type_params: bool,
    /// Whether the `--allow-string-length-expression` extension is enabled.
    /// When false, a string length written as an expression is rejected
    /// outright (P4139) rather than evaluated.
    allow_string_length_expression: bool,
    diagnostics: Vec<Diagnostic>,
}

impl ConstantResolver {
    /// The constant that `reference`, written at `span`, names, or P4030 when
    /// it names none that is known here.
    fn find(
        &self,
        reference: &ConstantReference,
        span: SourceSpan,
    ) -> Result<&ConstantInfo, Diagnostic> {
        let key = |name: &Id| name.to_string().to_uppercase();
        let found = match reference {
            ConstantReference::Bare(name) => self.constants.get(&key(name)),
            ConstantReference::InList { list, name } => self
                .in_gvls
                .get(&key(list))
                .and_then(|constants| constants.get(&key(name))),
            ConstantReference::Field { .. } => None,
        };
        found.ok_or_else(|| {
            Diagnostic::problem(
                Problem::UndefinedConstantReference,
                Label::span(span, format!("Constant '{reference}' is not defined")),
            )
        })
    }

    /// Enters a scope that declares `variables`: their constants become
    /// known until the fold leaves it.
    fn enter<'a>(&mut self, variables: impl IntoIterator<Item = &'a VarDecl>) {
        self.scopes.push(self.constants.clone());
        collect_from_var_decls(variables, &mut self.constants);
    }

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

    /// Evaluates an array bound or a string length written as a constant
    /// expression (`N - 1`).
    ///
    /// The operands are integer literals and the integer constants this pass
    /// collected (with the same POU scoping as a bound that is a bare name);
    /// the operators are `+`, `-`, `*` and unary minus, with parentheses.
    /// Those are the operators TwinCAT (XAE 4024.66) has been confirmed to
    /// accept in a bound; `/`, `MOD` and `**` have not been, so they are
    /// rejected rather than accepted on IronPLC's own authority (ADR-0036).
    /// `SIZEOF` of a type's name is a literal by now in a bound, and still a
    /// call in a string length: RuSTy, which accepts an expression there,
    /// does not evaluate `SIZEOF` in one.
    /// Anything else does not reduce to a constant.
    fn evaluate(&self, expr: &Expr, parameter: Parameter) -> Result<i128, Diagnostic> {
        if let Some(reference) = ConstantReference::of(&expr.kind) {
            return self
                .find(&reference, expr.span())
                .map(|info| info.value as i128);
        }
        match &expr.kind {
            ExprKind::Const(ConstantKind::IntegerLiteral(lit)) => Ok(integer_value(lit)),
            ExprKind::Expression(inner) => self.evaluate(inner, parameter),
            ExprKind::UnaryOp(unary) if unary.op == UnaryOp::Neg => {
                let value = self.evaluate(&unary.term, parameter)?;
                value
                    .checked_neg()
                    .ok_or_else(|| fold_error_to_diagnostic(FoldError::Overflow, expr.span()))
            }
            ExprKind::BinaryOp(binary) => match binary.op {
                Operator::Add | Operator::Sub | Operator::Mul => {
                    let left = self.evaluate(&binary.left, parameter)?;
                    let right = self.evaluate(&binary.right, parameter)?;
                    fold_integer_binary(&binary.op, left, right)
                        .map_err(|e| fold_error_to_diagnostic(e, expr.span()))
                }
                Operator::Div | Operator::Mod | Operator::Pow => Err(Diagnostic::problem(
                    parameter.not_constant(),
                    Label::span(
                        expr.span(),
                        format!(
                            "Operator {} is not accepted in {}",
                            binary.op,
                            parameter.describe()
                        ),
                    ),
                )),
            },
            _ => Err(parameter.not_constant_at(expr)),
        }
    }

    /// The value of `expr`, a string length written as an expression.
    fn string_length(&self, expr: &Expr) -> Result<Integer, Diagnostic> {
        if !self.allow_string_length_expression {
            return Err(Diagnostic::problem(
                Problem::StringLengthExpressionNotAllowed,
                Label::span(expr.span(), "Expression used as a string length"),
            ));
        }
        let value = self.evaluate(expr, Parameter::StringLength)?;
        let value = u128::try_from(value).map_err(|_| {
            Diagnostic::problem(
                Problem::StringLengthNotConstantExpression,
                Label::span(expr.span(), format!("Length {value} is negative")),
            )
        })?;
        Ok(Integer {
            value,
            span: expr.span(),
        })
    }

    /// The value of the constant `reference`, named `name` and written at
    /// `span`, as a string length or a bound that is one constant. `None`
    /// once a diagnostic says why it has none.
    fn length_constant(
        &mut self,
        reference: &ConstantReference,
        name: &Id,
        span: SourceSpan,
    ) -> Option<Integer> {
        if self.reject_if_not_allowed(name) {
            return None;
        }
        match self.find(reference, span.clone()) {
            Ok(info) => Some(Integer {
                value: info.value,
                span,
            }),
            Err(diagnostic) => {
                self.diagnostics.push(diagnostic);
                None
            }
        }
    }
}

impl<E> Fold<E> for ConstantResolver {
    fn fold_integer_ref(&mut self, node: IntegerRef) -> Result<IntegerRef, E> {
        let resolved = match &node {
            IntegerRef::Literal(_) => None,
            IntegerRef::Constant(constant) => {
                self.length_constant(&constant.as_ref().into(), &constant.name, constant.span())
            }
            // A constant written with a library prefix
            // (`Tc2_System.MAX_STRING_LENGTH`) is a constant, as its name
            // alone is (`xform_resolve_library_prefixes`), not an expression.
            IntegerRef::Expression(expr) => match ConstantReference::of(&expr.kind) {
                Some(reference @ ConstantReference::Bare(name)) => {
                    self.length_constant(&reference, name, expr.span())
                }
                _ => match self.string_length(expr) {
                    Ok(length) => Some(length),
                    Err(diagnostic) => {
                        self.diagnostics.push(diagnostic);
                        None
                    }
                },
            },
        };
        // Unresolved, the node is returned as-is; the diagnostic will cause
        // an error.
        Ok(resolved.map_or(node, IntegerRef::Literal))
    }

    fn fold_signed_integer_ref(&mut self, node: SignedIntegerRef) -> Result<SignedIntegerRef, E> {
        match node {
            // A typed integer is a CASE label's bound, which is no reference.
            SignedIntegerRef::Literal(_) | SignedIntegerRef::Typed(_) => Ok(node),
            SignedIntegerRef::Constant(ref constant) => {
                if self.reject_if_not_allowed(&constant.name) {
                    return Ok(node);
                }
                let span = constant.span();
                match self.find(&constant.as_ref().into(), span.clone()) {
                    Ok(info) => Ok(SignedIntegerRef::Literal(SignedInteger {
                        value: Integer {
                            value: info.value,
                            span,
                        },
                        is_neg: false,
                    })),
                    Err(diagnostic) => {
                        self.diagnostics.push(diagnostic);
                        Ok(node)
                    }
                }
            }
            SignedIntegerRef::Expression(ref expr) => {
                if !self.allow_constant_type_params {
                    self.diagnostics.push(
                        Diagnostic::problem(
                            Problem::ConstantTypeParamNotAllowed,
                            Label::span(expr.span(), "Constant expression used as an array bound"),
                        )
                        .with_help(
                            "Use an integer literal as the array bound, or enable the \
                             --allow-constant-type-params extension.",
                        ),
                    );
                    return Ok(node);
                }
                match self.evaluate(expr, Parameter::ArrayBound) {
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

    /// Opens the scope of a declaration: the constants it declares become
    /// known until the fold leaves it.
    ///
    /// The match is exhaustive so that a kind of scope that registers no
    /// variables says so here, rather than being inferred from an absent
    /// arm.
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), E> {
        match node {
            ScopeNode::Function(node) => self.enter(&node.variables),
            ScopeNode::FunctionBlock(node) => self.enter(&node.variables),
            ScopeNode::Program(node) => self.enter(&node.variables),
            // A method, or a property's accessor, sees its own constants,
            // whether its `VAR CONSTANT` comes before or after the use, as
            // well as those of the POU it is declared in.
            ScopeNode::Method(node) => self.enter(node.all_variables()),
            ScopeNode::MethodPrototype(_) => self.enter([]),
            // An interface declares no variables of its own.
            ScopeNode::Interface(_) => self.enter([]),
            // A global variable list's constants are kept by the list's name
            // (`in_gvls`), not by their own.
            ScopeNode::GlobalVariableList(_) => self.enter([]),
        }
        Ok(())
    }

    fn exit_scope(&mut self) {
        if let Some(outer) = self.scopes.pop() {
            self.constants = outer;
        }
    }
}

#[cfg(test)]
mod bound_expression_tests;

#[cfg(test)]
mod string_length_tests;

#[cfg(test)]
mod tests;
