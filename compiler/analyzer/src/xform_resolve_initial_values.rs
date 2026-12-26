//! Transformation that records, on every declaration, the value it starts
//! with.
//!
//! What a variable starts with is a language rule, decided here once so that
//! every back end stores the same value (ADR-0056 states the principle).
//! The rule, for a variable of type `T`, applied in order:
//!
//! 1. the declaration's own initializer;
//! 2. else the default `T` declares, through every alias and subrange layer;
//! 3. else `T`'s implicit default: an enumeration's default member, a
//!    subrange's lower bound, an empty string, `NULL`, or zero;
//!
//! recursively for every field and element. A partial structure initializer
//! leaves the fields it does not name at their defaults; an array
//! initializer is expanded (`2(5)`, `3()`), and the elements it does not
//! reach take the element default. A function block instance starts with
//! the values the block declares for its variables, with the instance's own
//! initializer applied over them.
//!
//! ```ignore
//! TYPE
//!     MYINT : INT := 7;
//!     RNG : DINT(10..100);
//!     P : STRUCT x : RNG; y : MYINT; z : INT := 3; END_STRUCT;
//! END_TYPE
//! VAR
//!     m : MYINT;                        (* 7 *)
//!     r : RNG;                          (* 10 *)
//!     p : P := (z := 4);                (* (x := 10, y := 7, z := 4) *)
//!     a : ARRAY[1..4] OF MYINT := [1, 2(5)];   (* [1, 5, 5, 7] *)
//! END_VAR
//! ```
//!
//! The value replaces the declaration's initializer: the pass completes the
//! initializer the program wrote, in place, so that its value slot holds the
//! whole starting value, every scalar a literal of the kind its type stores
//! (an integer that initializes a `REAL` becomes a real literal) and every
//! field and element listed (an array flat, in storage order). The parts the
//! program did not write at the declaration have synthesized spans
//! ([`SourceSpan::synthesized`](ironplc_dsl::core::SourceSpan::synthesized)),
//! so a renderer that shows the program as written leaves them out. A
//! declaration holds one answer to what it starts with, and a back end reads
//! it without deciding anything.
//!
//! ```ignore
//! p : P := (z := 4);
//! (* becomes, with the synthesized parts in brackets: *)
//! p : P := ([x := 10,] [y := 7,] z := 4);
//! ```
//!
//! An input a call of a standard function omits
//! ([`ExprKind::OmittedInput`]) starts from the default of the type the call
//! gives it, as a variable of that type does, and the pass writes that value
//! in its place.
//!
//! A function's or method's result, which the program declares only by its
//! return type, gets a [`VarDecl`] of its own
//! ([`FunctionDeclaration::result`]) with its initializer made the same way.
//!
//! The pass also records which variables start again on every call: a
//! function's or method's `VAR`, `VAR_TEMP` and result, and a program's or
//! function block's `VAR_TEMP`. A program's or function block's other
//! variables are set once.
//!
//! A value the pass cannot resolve -- one outside its type, an array
//! initializer with too many values -- leaves the declaration as written; a
//! semantic rule reports why. The pass reports nothing itself.
//!
//! The pass is to run after implicit conversions are recorded, so that a
//! function block member initialized by an expression (an extension) keeps
//! the conversions the expression's compilation needs, and after the range
//! rule, which checks the literals the program wrote. `analyze` does not run
//! it: code generation runs it on a copy of the analyzed library as the
//! first step of lowering, so the analyzed library stays the program as
//! written for every other reader. The defaults of the declared types are
//! resolved earlier, by
//! [`TypeDefaults::of`], from the declarations as the program wrote them,
//! and kept on the [`SemanticContext`].
//!
//! See `specs/design/initial-values.md`.

mod resolver;
mod scalar;
mod value;

pub use resolver::TypeDefaults;

use std::convert::Infallible;

use ironplc_dsl::common::*;
use ironplc_dsl::core::Id;
use ironplc_dsl::fold::Fold;
use ironplc_dsl::textual::{ExprKind, ExprType, NamedInput};
use ironplc_dsl::type_id::TypeId;

use crate::semantic_context::SemanticContext;
use crate::semantic_type::SemanticType;
use crate::type_environment::TypeEnvironment;
use crate::value_type::spelling;
use resolver::Resolver;
use value::{Shape, Value};

/// Completes the initializer of every declaration in `library` with the
/// value the declaration starts with, makes the result variable of every
/// function and method, and marks the declarations that start again on
/// every call.
pub fn apply(library: Library, context: &SemanticContext) -> Library {
    let resolver = Resolver::new(
        context.types(),
        context.type_defaults(),
        context.compiler_options().policy_default_string_length,
        context.compiler_options().temporal_policies(),
    );
    let mut folder = InitialValueFolder {
        types: context.types(),
        resolver,
    };
    let Ok(library) = folder.fold_library(library);
    library
}

struct InitialValueFolder<'a> {
    types: &'a TypeEnvironment,
    resolver: Resolver<'a>,
}

impl InitialValueFolder<'_> {
    /// Marks the variables of a function or method that start again on
    /// every call: its `VAR`, `VAR_TEMP` and `VAR_OUTPUT` declarations.
    fn mark_reset_on_call(variables: &mut [VarDecl]) {
        for variable in variables {
            variable.reset_on_call =
                variable.var_type.is_local() || variable.var_type == VariableType::Output;
        }
    }

    /// Marks the variables of a program or function block that start again
    /// on every call: its `VAR_TEMP` declarations. A program is called once
    /// each scan.
    fn mark_temporaries(variables: &mut [VarDecl]) {
        for variable in variables {
            variable.reset_on_call = variable.var_type == VariableType::VarTemp;
        }
    }

    /// The variable that holds the result of the function or method `name`,
    /// which returns `return_type`: it starts at the default of the type,
    /// again on every call. `None` when that default could not be resolved,
    /// which a rule reports.
    fn result_variable(&mut self, name: &Id, return_type: &FunctionReturnType) -> ResultVariable {
        let variable = self.resolver.return_value(return_type).and_then(|value| {
            let (initializer, type_id) = self.result_initializer(return_type, value)?;
            Some(Box::new(VarDecl {
                identifier: VariableIdentifier::Symbol(name.clone()),
                var_type: VariableType::Var,
                qualifier: DeclarationQualifier::Unspecified,
                initializer,
                block: next_block_id(),
                type_id,
                reset_on_call: true,
                edge: None,
            }))
        });
        ResultVariable(variable)
    }

    /// The input `name` a call omits, as a variable of the type `id` that
    /// starts with `value`. An anonymous type is named by its spelling, which
    /// only labels the initializer: its value is read at the type `id`.
    fn omitted_input_start(&self, name: &Id, id: TypeId, value: Value) -> Option<Box<VarDecl>> {
        let type_name = self
            .types
            .name_of(id)
            .cloned()
            .unwrap_or_else(|| TypeName::from(spelling(self.types, id).as_str()));
        let initializer = value::initializer_of(&type_name, self.shape_of(id)?, value)?;
        Some(Box::new(VarDecl {
            identifier: VariableIdentifier::Symbol(name.clone()),
            var_type: VariableType::Input,
            qualifier: DeclarationQualifier::Unspecified,
            initializer,
            block: next_block_id(),
            type_id: Some(id),
            reset_on_call: false,
            edge: None,
        }))
    }

    /// The initializer of a result of the type `return_type` that starts
    /// with `value`, and the id of the type.
    fn result_initializer(
        &self,
        return_type: &FunctionReturnType,
        value: Value,
    ) -> Option<(InitialValueAssignmentKind, Option<TypeId>)> {
        match return_type {
            FunctionReturnType::Named(type_name) => {
                let id = self.types.id_of(type_name)?;
                let shape = self.shape_of(id)?;
                Some((value::initializer_of(type_name, shape, value)?, Some(id)))
            }
            FunctionReturnType::String(spec) | FunctionReturnType::WString(spec) => {
                let Value::Constant(ConstantKind::CharacterString(literal)) = value else {
                    return None;
                };
                let initializer = StringInitializer {
                    length: spec.length.clone(),
                    width: spec.width.clone(),
                    initial_value: Some(literal),
                    keyword_span: spec.keyword_span.clone(),
                };
                let id = self.types.id_of(&initializer.type_name());
                Some((InitialValueAssignmentKind::String(initializer), id))
            }
            // The type has no name to label the initializer with, so it
            // spells the subrange in place, as the declaration does.
            FunctionReturnType::Subrange(subrange) => {
                let bare = InitialValueAssignmentKind::Subrange(
                    SubrangeInitialValueAssignment::bare(subrange.spec.clone()),
                );
                Some((value::complete(&bare, value)?, Some(subrange.type_id?)))
            }
            // Likewise a reference spelled in place, which starts unbound.
            FunctionReturnType::Reference(reference) => {
                let bare = InitialValueAssignmentKind::Reference(ReferenceInitializer {
                    target: reference.spec.target.clone(),
                    initial_value: None,
                    syntax: reference.spec.syntax,
                });
                Some((value::complete(&bare, value)?, Some(reference.type_id?)))
            }
        }
    }

    /// The initializer of `node`, which states no value, rebuilt in the kind
    /// its type takes and holding `value`. A declaration the type resolver
    /// does not classify (a top-level `VAR_GLOBAL` of a structure type, an
    /// extension) keeps the kind the parser gave it, which has no slot for
    /// the value of a structure or an array.
    fn retyped(&self, node: &VarDecl, value: Value) -> Option<InitialValueAssignmentKind> {
        let type_name = match &node.initializer {
            InitialValueAssignmentKind::Simple(SimpleInitializer {
                type_name,
                initial_value: None,
            })
            | InitialValueAssignmentKind::LateResolvedType(LateResolvedInitializer {
                type_name,
                initial_value: None,
            }) => type_name,
            _ => return None,
        };
        let shape = self.shape_of(node.type_id?)?;
        value::initializer_of(type_name, shape, value)
    }

    /// Which kind of initializer a variable of the type `id` takes.
    fn shape_of(&self, id: TypeId) -> Option<Shape> {
        Some(match &self.types.get_by_id(id)?.representation {
            SemanticType::Structure { .. } => Shape::Structure,
            SemanticType::FunctionBlock { .. } => Shape::FunctionBlock,
            SemanticType::Array { .. } => Shape::Array,
            SemanticType::Enumeration { .. } => Shape::Enumerated,
            SemanticType::Subrange { .. } => Shape::Subrange,
            SemanticType::Reference { .. } => {
                let target = self.types.referenced_type(id)?;
                Shape::Reference(self.types.name_of(target)?.clone())
            }
            _ => Shape::Simple,
        })
    }
}

impl Fold<Infallible> for InitialValueFolder<'_> {
    /// An input a call of a standard function omits takes the value a
    /// variable of the type the call gives it starts with: a literal, an
    /// enumerated value or `NULL` in its place. One of an array, a structure
    /// or a function block type, whose value no expression can write, holds
    /// that variable instead, as a declaration of the input whose initializer
    /// is completed with the value
    /// ([`OmittedInput::start`](ironplc_dsl::textual::OmittedInput::start)).
    fn fold_named_input(&mut self, node: NamedInput) -> Result<NamedInput, Infallible> {
        let mut node = node.recurse_fold(self)?;
        let Some(id) = node.expr.expr_type.as_ref().and_then(ExprType::type_id) else {
            return Ok(node);
        };
        let ExprKind::OmittedInput(omitted) = &mut node.expr.kind else {
            return Ok(node);
        };
        let kind = match self.resolver.type_default(id) {
            Some(Value::Constant(constant)) => ExprKind::Const(constant),
            Some(Value::Enumerated(value)) => ExprKind::EnumeratedValue(value),
            Some(Value::Reference(ReferenceInitialValue::Null(span))) => ExprKind::Null(span),
            Some(value @ (Value::Array(_) | Value::Structure(_))) => {
                omitted.start = self.omitted_input_start(&node.name, id, value);
                return Ok(node);
            }
            Some(Value::Reference(ReferenceInitialValue::Ref(_)) | Value::Expression(_)) | None => {
                return Ok(node)
            }
        };
        node.expr.kind = kind;
        Ok(node)
    }

    fn fold_var_decl(&mut self, node: VarDecl) -> Result<VarDecl, Infallible> {
        let initializer = self.resolver.declaration(&node).and_then(|value| {
            value::complete(&node.initializer, value.clone()).or_else(|| self.retyped(&node, value))
        });
        Ok(match initializer {
            Some(initializer) => VarDecl {
                initializer,
                ..node
            },
            None => node,
        })
    }

    fn fold_program_declaration(
        &mut self,
        node: ProgramDeclaration,
    ) -> Result<ProgramDeclaration, Infallible> {
        let mut node = node.recurse_fold(self)?;
        Self::mark_temporaries(&mut node.variables);
        Ok(node)
    }

    fn fold_function_block_declaration(
        &mut self,
        node: FunctionBlockDeclaration,
    ) -> Result<FunctionBlockDeclaration, Infallible> {
        let mut node = node.recurse_fold(self)?;
        Self::mark_temporaries(&mut node.variables);
        Ok(node)
    }

    fn fold_function_declaration(
        &mut self,
        node: FunctionDeclaration,
    ) -> Result<FunctionDeclaration, Infallible> {
        let mut node = node.recurse_fold(self)?;
        Self::mark_reset_on_call(&mut node.variables);
        if let Some(return_type) = &node.return_type {
            node.result = self.result_variable(&node.name, return_type);
        }
        Ok(node)
    }

    fn fold_method_declaration(
        &mut self,
        node: MethodDeclaration,
    ) -> Result<MethodDeclaration, Infallible> {
        let mut node = node.recurse_fold(self)?;
        Self::mark_reset_on_call(&mut node.variables);
        if let Some(return_type) = &node.return_type {
            node.result = self.result_variable(&node.name, return_type);
        }
        Ok(node)
    }
}

#[cfg(test)]
mod tests;
