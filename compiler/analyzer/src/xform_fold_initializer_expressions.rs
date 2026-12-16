//! Transform that folds constant-expression `VAR` initializers into plain
//! literal initializers.
//!
//! The IEC 61131-3 standard's `constant()` grammar production only permits
//! a bare literal in a `VAR` initializer position (e.g. `x : LREAL := 4.25;`).
//! Real CODESYS/TwinCAT code commonly uses a constant *expression* instead
//! (e.g. `scaled : LREAL := SCALE*4.0;`). The parser accepts this broader
//! form unconditionally, producing `InitialValueAssignmentKind::SimpleExpr`
//! — a placeholder that this pass always normalizes away before any other
//! semantic pass runs, so that no downstream pass ever sees `SimpleExpr`.
//! Two independent questions decide what the normalized `Simple` looks
//! like:
//!
//! - **Is the expression allowed here?** With
//!   `--allow-constant-initializer-expressions` disabled, every `SimpleExpr`
//!   is diagnosed (P4037) whatever it contains. With it enabled, only an
//!   expression that fails to reduce is diagnosed (P4038, or P4039/P4040
//!   when the fold itself has no defined result).
//! - **Does it reduce?** Substituting references to known
//!   `CONSTANT`-qualified declarations and then folding arithmetic either
//!   yields a constant or does not. When it does, the resulting `Simple`
//!   carries that value — *including* when the flag is off and P4037 has
//!   already failed the build. Only an expression that does not reduce
//!   normalizes to an uninitialized `Simple`.
//!
//! Folding an initializer the flag has already rejected looks pointless,
//! since the build fails either way. It is what stops a `VAR CONSTANT` from
//! *also* being reported as uninitialized (P4008) when it plainly carries an
//! initializer; that cascade belongs to the unfoldable case alone, in either
//! flag state.
//!
//! One asymmetry follows from the order the disabled-flag arm works in: it
//! diagnoses first, then folds, and keeps only the fold's outcome, not its
//! error. So `bad : INT := 10/ZERO` reports P4037 alone there, where the
//! enabled arm reports P4039.
//!
//! An initializer that is exactly one constant's name (`x : UDINT := C;`)
//! is the smallest constant expression. Substituting the value leaves a
//! literal, and the literal checks that follow would accept it for any type
//! of the same family (`C : UDINT` initializing an `INT`), although the same
//! `C` assigned in a statement is rejected. So the enabled arm first checks
//! the constant's declared type against the variable's, with the relation an
//! assignment uses, and reports P4022 on a mismatch; the initializer is then
//! normalized to an uninitialized `Simple`, as for an expression that does
//! not reduce. A longer expression has no declared type to check and is
//! accepted on its value alone, as before.
//!
//! A constant may itself be initialized by a constant expression
//! (`d2r : LREAL := PI/180.0;`), and is then known by the value it folds
//! to. The constants of a scope are registered literals first, then
//! expressions in declaration order, each folded against the constants
//! known by then; every initializer is folded afterwards against all of
//! them. So a constant's value is known when each constant its expression
//! names is a literal or is declared before it, and no dependency order is
//! computed. Two constants that name each other never reduce (P4038).
//!
//! A constant a named global variable list declares (a TwinCAT `.TcGVL`)
//! is reached through the list's name: `GVL.cLimit` names it, and is a
//! named constant like `C` in everything above. A variable that a POU
//! declares with the list's name hides the list inside that POU. The bare
//! name (`cLimit`) does not reach the constant yet, although TwinCAT
//! resolves it for a list that is not `{attribute 'qualified_only'}`: that
//! needs the attribute, which IronPLC does not interpret yet
//! (<https://github.com/ironplc/ironplc/issues/2718>).
//!
//! With `--allow-sizeof`, `SIZEOF` of a type's name (`SIZEOF(ST_Rec)`) is
//! a constant too: the type's size, as `declared_size` computes it. A type
//! whose size that does not compute is reported as not supported, rather
//! than as an expression that does not reduce.
//!
//! The same extension serves two more positions. A `TYPE` default
//! (`TYPE MyInt : UDINT := C;`) is a `SimpleExpr` like a variable's and
//! folds the same way. A string initializer (`s : STRING[20] := NAME;`) is
//! a `StringExpr`, which keeps the length a `SimpleExpr` cannot, and is
//! normalized to `String` with the literal its expression folds to; a value
//! that folds to anything but a string is reported as P4022. A `CONSTANT`
//! string is a named constant like any other.
//!
//! ## Before
//!
//! ```ignore
//! VAR
//!     scaled : LREAL := SCALE*4.0;
//! END_VAR
//! ```
//!
//! ## After
//!
//! ```ignore
//! VAR
//!     scaled : LREAL := 10.0;
//! END_VAR
//! ```

use ironplc_dsl::common::*;
use ironplc_dsl::core::{Id, Located};
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::fold::Fold;
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::textual::*;
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

use std::collections::HashMap;

use crate::constant_folding::{
    fold_error_to_diagnostic, make_integer_constant, try_fold_binary, try_fold_unary, FoldError,
};
use crate::constant_reference::ConstantReference;
use crate::declared_size::{sizeof_operand, ConstantValues, DeclaredSizes, SizeError};
use crate::scoped_table::{ScopedTable, Value};
use crate::type_compat::are_types_compatible;
use crate::type_environment::TypeEnvironment;

/// A `CONSTANT` declaration whose value is a literal: the literal, and the
/// type the constant was declared with.
#[derive(Clone, Debug)]
struct NamedConstant {
    type_name: TypeName,
    value: ConstantKind,
}

impl Value for NamedConstant {}

/// A variable a declaration the traversal is inside declares, constant or
/// not.
#[derive(Debug)]
struct Declared;

impl Value for Declared {}

/// The constants an initializer can name: those reached by a bare name, in
/// the scopes the traversal is inside, and those a named global variable
/// list declares, reached through the list's name.
struct KnownConstants {
    scoped: ScopedTable<'static, Id, NamedConstant>,
    /// By list name, then by the constant's name in the list.
    in_lists: HashMap<Id, ScopedTable<'static, Id, NamedConstant>>,
    /// Every variable the scopes the traversal is inside declare. A
    /// variable with a list's name hides the list there: `GVL.cLimit` is
    /// then the variable's field, which is no constant.
    declared: ScopedTable<'static, Id, Declared>,
    /// The type declarations, for `SIZEOF` of a type name, or `None` when
    /// `--allow-sizeof` is off.
    type_sizes: Option<DeclaredSizes>,
}

impl KnownConstants {
    /// Opens the scope of a declaration whose variables are `variables`.
    fn enter<'a>(&mut self, variables: impl IntoIterator<Item = &'a VarDecl>) {
        self.scoped.enter();
        self.declared.enter();
        let variables: Vec<&VarDecl> = variables.into_iter().collect();
        for decl in &variables {
            if let Some(name) = decl.identifier.symbolic_id() {
                self.declared.try_add(name, Declared);
            }
        }
        self.register(None, &variables);
    }

    /// Registers each `CONSTANT` declaration in `decls` whose value is
    /// known: into the current (innermost) scope of the constants reached
    /// by a bare name, or into those of the global variable list `list`.
    ///
    /// Literal values go first. A constant whose initializer is an
    /// expression is folded next, in declaration order, against the
    /// constants registered by then, and is registered when it reduces.
    /// No ordering of the declarations is computed: two constants that
    /// name each other never reduce, and are each reported when their
    /// initializers are normalized.
    ///
    /// A name already present *in that same scope* keeps its first value:
    /// the repeat is the symbol environment's to report (P4014), so it is
    /// not diagnosed a second time from this table. Shadowing an outer
    /// scope's constant (e.g. a function-local constant with the same name
    /// as a global) is unaffected, since that lives in a different scope
    /// entirely.
    fn register(&mut self, list: Option<&Id>, decls: &[&VarDecl]) {
        for expressions in [false, true] {
            for decl in decls {
                let is_expression = matches!(
                    decl.initializer,
                    InitialValueAssignmentKind::SimpleExpr(_)
                        | InitialValueAssignmentKind::StringExpr(_)
                );
                if decl.qualifier != DeclarationQualifier::Constant || is_expression != expressions
                {
                    continue;
                }
                let name = match &decl.identifier {
                    VariableIdentifier::Symbol(id) => id.clone(),
                    VariableIdentifier::Direct(d) => match &d.name {
                        Some(name) => name.clone(),
                        None => continue,
                    },
                };
                let Some(constant) = self.value_of(&decl.initializer) else {
                    continue;
                };
                let table = match list {
                    None => &mut self.scoped,
                    Some(list) => self
                        .in_lists
                        .entry(list.clone())
                        .or_insert_with(ScopedTable::new),
                };
                table.try_add(&name, constant);
            }
        }
    }

    /// The value a constant declared with `initializer` has, when it is a
    /// literal or an expression that folds to one against the constants
    /// known now.
    ///
    /// A string constant is its literal, declared with the string type's
    /// keyword: the length takes no part in whether a constant may
    /// initialize a variable. An expression is folded here only to learn
    /// the value; whether it is allowed, and every diagnostic about it, is
    /// left to the normalization of the initializer itself.
    fn value_of(&self, initializer: &InitialValueAssignmentKind) -> Option<NamedConstant> {
        let fold = |expr: &Expr| match substitute_and_fold(expr.clone(), self) {
            Ok(Expr {
                kind: ExprKind::Const(value),
                ..
            }) => Some(value),
            _ => None,
        };
        match initializer {
            InitialValueAssignmentKind::Simple(simple) => {
                simple.initial_value.clone().map(|value| NamedConstant {
                    type_name: simple.type_name.clone(),
                    value,
                })
            }
            InitialValueAssignmentKind::SimpleExpr(simple) => {
                fold(&simple.initial_value).map(|value| NamedConstant {
                    type_name: simple.type_name.clone(),
                    value,
                })
            }
            InitialValueAssignmentKind::String(string) => {
                string.initial_value.clone().map(|literal| NamedConstant {
                    type_name: TypeName::from(string.width.keyword()),
                    value: ConstantKind::CharacterString(literal),
                })
            }
            InitialValueAssignmentKind::StringExpr(string) => match fold(&string.initial_value) {
                Some(ConstantKind::CharacterString(literal)) => Some(NamedConstant {
                    type_name: TypeName::from(string.width.keyword()),
                    value: ConstantKind::CharacterString(literal),
                }),
                _ => None,
            },
            _ => None,
        }
    }

    fn exit(&mut self) {
        self.scoped.exit();
        self.declared.exit();
    }

    /// The size of the type that `kind` asks for, when `kind` is `SIZEOF` of
    /// the name of a type (see `declared_size`) and `--allow-sizeof` is on:
    /// the size, or why IronPLC does not compute it. `None` for anything
    /// else, a variable's name included, which does not reduce.
    fn type_size(&self, kind: &ExprKind) -> Option<Result<u128, String>> {
        let sizes = self.type_sizes.as_ref()?;
        let name = sizeof_operand(kind)?;
        if self.declared.find(name).is_some() {
            return None;
        }
        match sizes.size_of(name, &ResolvedConstants) {
            Ok(size) => Some(Ok(size)),
            Err(SizeError::NotAType) => None,
            Err(SizeError::Unsupported(reason)) => Some(Err(reason)),
        }
    }

    /// The constant that `kind` names, when it is exactly a reference to a
    /// known one: a bare name (`C`), or a name reached through a global
    /// variable list (`GVL.C`).
    fn referenced_by(&self, kind: &ExprKind) -> Option<&NamedConstant> {
        match ConstantReference::of(kind)? {
            ConstantReference::Bare(name) => self.scoped.find(name),
            ConstantReference::InList { list, name } if self.declared.find(list).is_none() => self
                .in_lists
                .get(list)
                .and_then(|constants| constants.find(name)),
            ConstantReference::InList { .. } => None,
        }
    }
}

pub fn apply(
    lib: Library,
    types: &TypeEnvironment,
    options: &CompilerOptions,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut folder = InitializerFolder {
        constants: collect_constants(&lib, options),
        types,
        options,
        diagnostics: Vec::new(),
    };

    // Diagnostics ride along with the normalized library rather than failing
    // the transform: every `SimpleExpr` is normalized away even when it is
    // diagnosed, so later passes must run over this result. Reverting to the
    // pre-transform library on a per-declaration diagnostic would leak
    // `SimpleExpr` nodes downstream (P9998 in
    // rule_var_decl_const_initialized).
    match folder.fold_library(lib) {
        Ok(result) => Ok((result, folder.diagnostics)),
        Err(e) => {
            let mut diagnostics = folder.diagnostics;
            diagnostics.push(e);
            Err(diagnostics)
        }
    }
}

/// Scan the library for top-level (`VAR_GLOBAL`) constant declarations whose
/// values are known (see `KnownConstants::register`), and for those of each
/// named global variable list.
///
/// Deliberately narrowed to true globals only -- `CONFIGURATION`/`RESOURCE`
/// global vars are scoped to their own configuration or resource (not
/// visible everywhere the way a top-level `VAR_GLOBAL` is), which this pass
/// does not yet model. Handling those "half global" vars correctly is
/// left for a follow-up rather than treating them as unconditionally
/// global here.
///
/// A list declared twice under one name keeps the constants of both, the
/// first value winning, as for a repeated top-level constant.
fn collect_constants(lib: &Library, options: &CompilerOptions) -> KnownConstants {
    let mut constants = KnownConstants {
        scoped: ScopedTable::new(),
        in_lists: HashMap::new(),
        declared: ScopedTable::new(),
        type_sizes: options.allow_sizeof.then(|| DeclaredSizes::of(lib)),
    };

    for element in &lib.elements {
        match element {
            LibraryElementKind::GlobalVarDeclarations(decls) => {
                constants.register(None, &decls.iter().collect::<Vec<_>>());
            }
            LibraryElementKind::GlobalVariableList(list) => {
                constants.register(Some(&list.name), &list.variables.iter().collect::<Vec<_>>());
            }
            _ => {}
        }
    }

    constants
}

/// Recursively substitutes known constant references and folds arithmetic
/// within an initializer's expression tree. Reuses the same binary/unary
/// folding rules as `xform_fold_constant_expressions`.
///
/// Cannot recurse into a cycle: `constants` only ever holds already-literal
/// values (see `KnownConstants::register`), never an expression referencing
/// another name, so a substituted value is always terminal -- there is
/// nothing left to look up again.
///
/// A substituted literal takes the span of the reference it replaces, so
/// that a diagnostic on the value (a range check, say) points at the
/// initializer that uses the constant rather than at the declaration that
/// defines it, and two initializers using the same constant are reported
/// separately.
///
/// Returns `Err` if a sub-expression is a genuine constant expression
/// (both operands known) whose operation has no defined result (division
/// by zero, overflow) -- distinct from simply not folding, which leaves
/// the node as an unfolded `BinaryOp`/`UnaryOp` for `normalize` to report
/// as "not a constant expression".
fn substitute_and_fold(expr: Expr, constants: &KnownConstants) -> Result<Expr, Diagnostic> {
    let span = expr.span();
    let kind = match expr.kind {
        ExprKind::BinaryOp(binary) => {
            let left = substitute_and_fold(binary.left, constants)?;
            let right = substitute_and_fold(binary.right, constants)?;
            let binary = BinaryExpr {
                op: binary.op,
                left,
                right,
            };
            try_fold_binary(&binary)
                .map_err(|e| fold_error_to_diagnostic(e, span))?
                .unwrap_or(ExprKind::BinaryOp(Box::new(binary)))
        }
        ExprKind::UnaryOp(unary) => {
            let term = substitute_and_fold(unary.term, constants)?;
            let unary = UnaryExpr { op: unary.op, term };
            try_fold_unary(&unary).unwrap_or(ExprKind::UnaryOp(Box::new(unary)))
        }
        ExprKind::Expression(inner) => {
            ExprKind::Expression(Box::new(substitute_and_fold(*inner, constants)?))
        }
        ExprKind::Deref(inner) => {
            ExprKind::Deref(Box::new(substitute_and_fold(*inner, constants)?))
        }
        // A `LateBound` name is usually already resolved to `Variable` by
        // xform_resolve_late_bound_expr_kind (which runs before this pass
        // in the normal pipeline), but is handled here too so this pass does
        // not depend on that ordering.
        // `SIZEOF` of a type's name is the type's size.
        function @ ExprKind::Function(_) => match constants.type_size(&function) {
            Some(Ok(size)) => match i128::try_from(size) {
                Ok(size) => ExprKind::Const(make_integer_constant(size, span)),
                Err(_) => return Err(fold_error_to_diagnostic(FoldError::Overflow, span)),
            },
            Some(Err(reason)) => {
                return Err(Diagnostic::not_supported(Label::span(
                    span,
                    format!("SIZEOF of {reason}"),
                )))
            }
            None => function,
        },
        reference @ (ExprKind::Variable(_) | ExprKind::LateBound(_)) => {
            match constants.referenced_by(&reference) {
                Some(constant) => ExprKind::Const(constant.value.clone().with_span(span)),
                None => reference,
            }
        }
        other => other,
    };

    Ok(Expr {
        kind,
        expr_type: expr.expr_type,
        span: expr.span,
    })
}

/// The lengths and bounds of the type declarations this pass sees, which
/// `xform_resolve_constant_expressions` has already reduced to literals: one
/// that is not a literal is not known.
struct ResolvedConstants;

impl ConstantValues for ResolvedConstants {
    fn length(&self, _length: &IntegerRef) -> Option<u128> {
        None
    }

    fn bound(&self, _bound: &SignedIntegerRef) -> Option<i128> {
        None
    }
}

struct InitializerFolder<'a> {
    constants: KnownConstants,
    types: &'a TypeEnvironment,
    options: &'a CompilerOptions,
    diagnostics: Vec<Diagnostic>,
}

impl InitializerFolder<'_> {
    /// The declared type of the constant that `e` names, when `e` is exactly
    /// one reference (`C` or `GVL.C`, not `C + 1`) to a known constant.
    fn named_constant_type(&self, e: &Expr) -> Option<&TypeName> {
        self.constants
            .referenced_by(&e.kind)
            .map(|constant| &constant.type_name)
    }

    /// Whether a constant declared with `constant_type` may initialize a
    /// variable declared with `variable_type`: the relation an assignment
    /// uses, asked of the elementary types the names resolve to, so an
    /// alias on either side compares as the type it names. A type that does
    /// not resolve to an elementary type is not checked here: an undeclared
    /// type is reported by the resolver, and a constant of an enumerated or
    /// a subrange type is the business of the passes that check those.
    fn constant_type_fits(&self, variable_type: &TypeName, constant_type: &TypeName) -> bool {
        match (
            self.types.resolve_elementary_type_name(variable_type),
            self.types.resolve_elementary_type_name(constant_type),
        ) {
            (Some(expected), Some(actual)) => {
                are_types_compatible(&expected, &actual, self.options)
            }
            _ => true,
        }
    }

    /// The literal that `initial_value`, written against `type_name`,
    /// folds to, or `None` with the reason diagnosed: P4037 when the dialect
    /// does not allow a constant expression here, P4022 when the expression
    /// is a constant whose declared type the position does not accept,
    /// P4038 when it does not reduce, or the fold's own error.
    fn fold_value(&mut self, type_name: &TypeName, initial_value: Expr) -> Option<ConstantKind> {
        if !self.options.allow_constant_initializer_expressions {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::ConstantInitializerExpressionNotAllowed,
                    Label::span(initial_value.span(), "Constant expression initializer"),
                )
                .with_context("type", &type_name.to_string()),
            );
            // Still fold when possible: the P4037 above already fails the
            // build, but keeping a foldable value prevents a misleading
            // cascade on `VAR CONSTANT` declarations, which would otherwise
            // be diagnosed as *uninitialized* when they plainly carry an
            // initializer.
            return match substitute_and_fold(initial_value, &self.constants) {
                Ok(folded) => match folded.kind {
                    ExprKind::Const(c) => Some(c),
                    _ => None,
                },
                Err(_) => None,
            };
        }

        // A bare constant name is checked by declared type before its value
        // replaces it (see the module documentation).
        let mismatch = self
            .named_constant_type(&initial_value)
            .filter(|constant_type| !self.constant_type_fits(type_name, constant_type))
            .cloned();
        if let Some(constant_type) = mismatch {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::InitializerTypeMismatch,
                    Label::span(
                        initial_value.span(),
                        format!("Constant of type {constant_type}"),
                    ),
                )
                .with_context("type", &type_name.to_string()),
            );
            return None;
        }

        match substitute_and_fold(initial_value, &self.constants) {
            Ok(folded) => match folded.kind {
                ExprKind::Const(c) => Some(c),
                _ => {
                    self.diagnostics.push(
                        Diagnostic::problem(
                            Problem::InitializerNotConstantExpression,
                            Label::span(folded.span(), "Initializer expression"),
                        )
                        .with_context("type", &type_name.to_string()),
                    );
                    None
                }
            },
            Err(diag) => {
                self.diagnostics.push(diag);
                None
            }
        }
    }

    /// Normalizes a `SimpleExprInitializer` back to `Simple`, folding it if
    /// possible and emitting a diagnostic otherwise. Always returns
    /// `Simple` so that no other pass ever observes `SimpleExpr`.
    fn normalize(&mut self, se: SimpleExprInitializer) -> InitialValueAssignmentKind {
        let initial_value = self.fold_value(&se.type_name, se.initial_value);
        InitialValueAssignmentKind::Simple(SimpleInitializer {
            type_name: se.type_name,
            initial_value,
        })
    }

    /// Normalizes a `StringExprInitializer` to `String`, as `normalize` does
    /// a `SimpleExpr`. The value has to fold to a string literal: a bare
    /// constant of another type is reported by `fold_value`, and an
    /// expression that folds to a value of another kind is reported here.
    fn normalize_string(&mut self, se: StringExprInitializer) -> InitialValueAssignmentKind {
        let type_name = se.type_name();
        let initial_value = match self.fold_value(&type_name, se.initial_value) {
            Some(ConstantKind::CharacterString(literal)) => Some(literal),
            Some(other) => {
                // Without the flag, P4037 is already reported and the fold
                // only avoids a cascade, so nothing more is said about the
                // value.
                if self.options.allow_constant_initializer_expressions {
                    self.diagnostics.push(
                        Diagnostic::problem(
                            Problem::InitializerTypeMismatch,
                            Label::span(other.span(), "Value is not a string"),
                        )
                        .with_context("type", &type_name.to_string()),
                    );
                }
                None
            }
            None => None,
        };
        InitialValueAssignmentKind::String(StringInitializer {
            length: se.length,
            width: se.width,
            initial_value,
            keyword_span: se.keyword_span,
        })
    }
}

impl Fold<Diagnostic> for InitializerFolder<'_> {
    fn fold_initial_value_assignment_kind(
        &mut self,
        node: InitialValueAssignmentKind,
    ) -> Result<InitialValueAssignmentKind, Diagnostic> {
        match node {
            InitialValueAssignmentKind::SimpleExpr(se) => Ok(self.normalize(se)),
            InitialValueAssignmentKind::StringExpr(se) => Ok(self.normalize_string(se)),
            other => InitialValueAssignmentKind::recurse_fold(other, self),
        }
    }

    /// Opens the scope of a declaration and registers the variables it
    /// declares, so that a `VAR CONSTANT` is visible to initializers
    /// within the declaration and to nothing outside it, and a variable
    /// with a list's name hides the list there.
    ///
    /// The match is exhaustive so that a kind of scope that does not
    /// register its variables says so here, rather than being inferred
    /// from an absent arm.
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Diagnostic> {
        let constants = &mut self.constants;

        match node {
            ScopeNode::Function(node) => constants.enter(&node.variables),
            ScopeNode::FunctionBlock(node) => constants.enter(&node.variables),
            ScopeNode::Program(node) => constants.enter(&node.variables),
            ScopeNode::Method(node) => constants.enter(node.all_variables()),
            ScopeNode::MethodPrototype(node) => constants.enter(&node.variables),
            // An interface declares no variables of its own.
            ScopeNode::Interface(_) => constants.enter([]),
            // A global variable list's constants are reached through the
            // list's name, from inside the list too. None is visible by its
            // bare name yet (see the module documentation).
            ScopeNode::GlobalVariableList(_) => constants.enter([]),
        }

        Ok(())
    }

    fn exit_scope(&mut self) {
        self.constants.exit();
    }
}

#[cfg(test)]
mod named_constant_tests;

#[cfg(test)]
mod global_variable_list_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod chained_constant_tests;

#[cfg(test)]
mod sizeof_tests;
