//! Transform that resolves constant references in type parameters.
//!
//! When a constant identifier is used in place of an integer literal in
//! positions like STRING lengths or array bounds (e.g., `STRING[MY_CONST]`),
//! this pass substitutes the constant's value so downstream analysis sees
//! only concrete integer literals. An array bound may also be a constant
//! expression (`ARRAY[0..N - 1]`), which this pass evaluates the same way.
//!
//! This is an extension — the IEC 61131-3 standard requires integer
//! literals in these positions. The `--allow-constant-type-params` flag
//! controls whether unresolved references are accepted or rejected.
//!
//! The bound of an array or a subrange type may name a constant that a
//! TwinCAT global variable list (GVL, a `.TcGVL`) declares, through the
//! GVL's name: `ARRAY[0..GVL.cLimit] OF INT`, `ARRAY[0..GVL.cLimit - 1] OF
//! INT`, `UINT(1..GVL.cLimit)`. A variable that a POU declares with the
//! GVL's name hides the GVL inside that POU, as it does for an initializer
//! (see `xform_fold_initializer_expressions`).

use std::collections::{HashMap, HashSet};

use ironplc_dsl::common::*;
use ironplc_dsl::core::{Id, Located};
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
use crate::declared_size::{sizeof_operand, ConstantValues, DeclaredSizes, SizeError};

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
    let sizes = DeclaredSizes::of(&lib);

    let mut resolver = ConstantResolver {
        globals: constants.clone(),
        constants,
        in_gvls,
        sizes,
        allow_sizeof: options.allow_sizeof,
        declared: HashSet::new(),
        scopes: vec![],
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

/// The names, in upper case, of the variables that `decls` declares.
fn declared_names<'a>(decls: &'a [&VarDecl]) -> impl Iterator<Item = String> + 'a {
    decls
        .iter()
        .filter_map(|decl| decl.identifier.symbolic_id())
        .map(|id| id.to_string().to_uppercase())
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

/// The constants known and the names declared outside a POU, restored when
/// the fold leaves it.
struct Scope {
    constants: HashMap<String, ConstantInfo>,
    declared: HashSet<String>,
}

struct ConstantResolver {
    constants: HashMap<String, ConstantInfo>,
    /// The constants declared outside every POU, which a type declaration
    /// names.
    globals: HashMap<String, ConstantInfo>,
    /// The type declarations, for `SIZEOF` of a type name.
    sizes: DeclaredSizes,
    /// Whether the `--allow-sizeof` extension is enabled.
    allow_sizeof: bool,
    /// The constants of each global variable list (GVL), by the GVL's name.
    in_gvls: HashMap<String, HashMap<String, ConstantInfo>>,
    /// The names of the variables the POU being folded declares. A GVL
    /// whose name is among them is hidden.
    declared: HashSet<String>,
    /// What each scope the fold is inside restores when the fold leaves
    /// it, innermost last.
    scopes: Vec<Scope>,
    /// Whether the `--allow-constant-type-params` extension is enabled.
    /// When false, a constant reference in a type parameter is rejected outright
    /// (P4029) rather than resolved.
    allow_constant_type_params: bool,
    diagnostics: Vec<Diagnostic>,
}

impl ConstantResolver {
    /// The constant that `constant` names, if it is known here.
    fn find(&self, constant: &ConstantRef) -> Option<&ConstantInfo> {
        match &constant.list {
            None => self
                .constants
                .get(&constant.name.to_string().to_uppercase()),
            Some(gvl) => self.find_in_gvl(gvl, &constant.name),
        }
    }

    /// The constant `name` that the GVL `gvl` declares, unless a variable of
    /// the POU being folded hides the GVL.
    fn find_in_gvl(&self, gvl: &Id, name: &Id) -> Option<&ConstantInfo> {
        let gvl = gvl.to_string().to_uppercase();
        if self.declared.contains(&gvl) {
            return None;
        }
        self.in_gvls
            .get(&gvl)?
            .get(&name.to_string().to_uppercase())
    }

    /// Enters a scope that declares `variables`: their constants become
    /// known and their names declared. Returns what [`Self::leave`] restores.
    fn enter<'a>(&mut self, variables: impl IntoIterator<Item = &'a VarDecl>) -> Scope {
        let variables: Vec<&VarDecl> = variables.into_iter().collect();
        let saved = Scope {
            constants: self.constants.clone(),
            declared: self.declared.clone(),
        };
        collect_from_var_decls(variables.iter().copied(), &mut self.constants);
        self.declared.extend(declared_names(&variables));
        saved
    }

    fn leave(&mut self, saved: Scope) {
        self.constants = saved.constants;
        self.declared = saved.declared;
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

    /// Evaluates an array bound written as a constant expression (`N - 1`).
    ///
    /// The operands are integer literals and the integer constants this pass
    /// collected (with the same POU scoping as a bound that is a bare name),
    /// a GVL's by the GVL's name (`GVL.cLimit`);
    /// the operators are `+`, `-`, `*` and unary minus, with parentheses.
    /// Those are the operators TwinCAT (XAE 4024.66) has been confirmed to
    /// accept in a bound; `/`, `MOD` and `**` have not been, so they are
    /// rejected rather than accepted on IronPLC's own authority (ADR-0036).
    /// With `--allow-sizeof`, `SIZEOF` of a type's name is the type's size
    /// (see `declared_size`), as TcUnit sizes a buffer from a record.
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
            ExprKind::Function(_) => match sizeof_operand(&expr.kind) {
                Some(name) if self.allow_sizeof && !self.is_declared(name) => {
                    self.type_size(name, expr)
                }
                _ => Err(not_constant_bound(expr)),
            },
            _ => Err(not_constant_bound(expr)),
        }
    }

    /// Whether the POU being folded declares a variable named `name`.
    fn is_declared(&self, name: &Id) -> bool {
        self.declared.contains(&name.to_string().to_uppercase())
    }

    /// The size of the type `name`, as `SIZEOF(name)`, the whole of
    /// `expr`, gives it (see `declared_size`). A name that is not a type
    /// is no constant (P4117); a type whose size IronPLC does not compute
    /// is not supported.
    fn type_size(&self, name: &Id, expr: &Expr) -> Result<i128, Diagnostic> {
        let globals = GlobalConstants {
            constants: &self.globals,
            in_gvls: &self.in_gvls,
        };
        match self.sizes.size_of(name, &globals) {
            Ok(size) => i128::try_from(size)
                .map_err(|_| fold_error_to_diagnostic(FoldError::Overflow, expr.span())),
            Err(SizeError::NotAType) => Err(Diagnostic::problem(
                Problem::ArrayBoundNotConstantExpression,
                Label::span(expr.span(), format!("'{name}' is not a type")),
            )),
            Err(SizeError::Unsupported(reason)) => Err(Diagnostic::not_supported(Label::span(
                expr.span(),
                format!("SIZEOF of {reason}"),
            ))),
        }
    }

    /// The value of the constant that `reference`, the whole of `expr`,
    /// names, or P4030 when it names none that is known here.
    fn reference_value(
        &self,
        reference: &ConstantReference,
        expr: &Expr,
    ) -> Result<i128, Diagnostic> {
        match reference {
            ConstantReference::Bare(id) => self.constant_value(id),
            ConstantReference::InList { list, name } => self
                .find_in_gvl(list, name)
                .map(|info| info.value as i128)
                .ok_or_else(|| {
                    Diagnostic::problem(
                        Problem::UndefinedConstantReference,
                        Label::span(
                            expr.span(),
                            format!("Constant '{list}.{name}' is not defined"),
                        ),
                    )
                }),
        }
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

/// The constants a type declaration can name: those declared outside every
/// POU, by name, and those of a global variable list, through its name.
struct GlobalConstants<'a> {
    constants: &'a HashMap<String, ConstantInfo>,
    in_gvls: &'a HashMap<String, HashMap<String, ConstantInfo>>,
}

impl GlobalConstants<'_> {
    fn find(&self, constant: &ConstantRef) -> Option<&ConstantInfo> {
        let name = constant.name.to_string().to_uppercase();
        match &constant.list {
            None => self.constants.get(&name),
            Some(list) => self
                .in_gvls
                .get(&list.to_string().to_uppercase())?
                .get(&name),
        }
    }
}

impl ConstantValues for GlobalConstants<'_> {
    fn length(&self, length: &IntegerRef) -> Option<u128> {
        match length {
            IntegerRef::Literal(literal) => Some(literal.value),
            IntegerRef::Constant(id) => self.find(&ConstantRef::bare(id.clone())).map(|c| c.value),
        }
    }

    fn bound(&self, bound: &SignedIntegerRef) -> Option<i128> {
        match bound {
            SignedIntegerRef::Constant(constant) => self.find(constant).map(|c| c.value as i128),
            _ => None,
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
            SignedIntegerRef::Constant(ref constant) => {
                if self.reject_if_not_allowed(&constant.name) {
                    return Ok(node);
                }
                match self.find(constant) {
                    Some(info) => Ok(SignedIntegerRef::Literal(SignedInteger {
                        value: Integer {
                            value: info.value,
                            span: constant.span(),
                        },
                        is_neg: false,
                    })),
                    None => {
                        self.diagnostics.push(Diagnostic::problem(
                            Problem::UndefinedConstantReference,
                            Label::span(
                                constant.span(),
                                format!("Constant '{constant}' is not defined"),
                            ),
                        ));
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

    /// Opens the scope of a declaration: the constants it declares become
    /// known, and the names of its variables declared, until the fold
    /// leaves it.
    ///
    /// The match is exhaustive so that a kind of scope that registers no
    /// variables says so here, rather than being inferred from an absent
    /// arm.
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), E> {
        let saved = match node {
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
            // A global variable list's constants are reached through the
            // list's name (`in_gvls`), not by their bare names.
            ScopeNode::GlobalVariableList(_) => self.enter([]),
        };
        self.scopes.push(saved);
        Ok(())
    }

    fn exit_scope(&mut self) {
        if let Some(saved) = self.scopes.pop() {
            self.leave(saved);
        }
    }
}

#[cfg(test)]
mod bound_expression_tests;

#[cfg(test)]
mod sizeof_bound_tests;

#[cfg(test)]
mod tests;
