//! A base set's overloads: a name that stands for a list of the base set's
//! own functions, one of which the argument's type selects (ADR-0094,
//! `specs/design/base-sets-and-library-definitions.md`, *Overloads*).
//!
//! [`declare`] declares each overload's name when the standard environments
//! are built, [`check`] holds each overload to the functions the base set has
//! once its ST sources are declared, and [`select`] chooses the
//! implementation a call's argument selects, which the analyzer then calls in
//! the overload's place.

use ironplc_base_sets::BaseSet;
use ironplc_dsl::{
    common::{ConstantKind, ElementaryTypeName, FunctionReturnType, GenericTypeName, TypeName},
    core::{FileId, Id, SourceSpan},
    diagnostic::{Diagnostic, Label},
    textual::{Expr, ExprKind, ExprType},
    type_id::TypeId,
};

use crate::{
    function_environment::{FunctionEnvironment, FunctionSignature},
    intermediates::stdlib_function::stdlib_parameter_type,
    semantic_type::{ParameterType, SemanticFunctionParameter},
    type_environment::TypeEnvironment,
    type_id,
    value_type::operand_name_of,
};

/// The result an overload's name is declared with before its argument
/// selects an implementation: one of any elementary type.
const PLACEHOLDER_RESULT: &str = "ANY_ELEMENTARY";

/// The type of the one input an overload's name is declared with. It takes
/// any argument, so that one no implementation takes is the overload's
/// problem (REQ-BSD-analyzer-032), not the argument's.
const PLACEHOLDER_INPUT_TYPE: &str = "ANY";

/// The input an overload's name is declared with.
const PLACEHOLDER_INPUT: &str = "IN";

/// Declares the name of each overload of `base_set`. A name the compilation
/// already has is an internal error: base sets are IronPLC's own files.
pub(crate) fn declare(
    base_set: &BaseSet,
    functions: &mut FunctionEnvironment,
) -> Result<(), Diagnostic> {
    for overload in base_set.overloads() {
        let signature = FunctionSignature::new(
            Id::from(overload.name.as_str()),
            Some(FunctionReturnType::Named(TypeName::from(
                PLACEHOLDER_RESULT,
            ))),
            vec![SemanticFunctionParameter {
                name: Id::from(PLACEHOLDER_INPUT),
                param_type: stdlib_parameter_type(PLACEHOLDER_INPUT_TYPE),
                is_input: true,
                is_output: false,
                is_inout: false,
                is_reference: false,
                is_read_only: false,
            }],
            SourceSpan::builtin(),
        );
        let implementations = overload
            .implementations
            .iter()
            .map(|name| Id::from(name.as_str()))
            .collect();
        functions
            .insert_overload(signature, implementations)
            .map_err(|_| {
                internal(
                    base_set.name(),
                    format!(
                        "overload {} has the name of a function the base set has",
                        overload.name
                    ),
                )
            })?;
    }
    Ok(())
}

/// Holds each overload of the function environment to the functions the
/// base set has: every implementation is one of them, all take the same
/// number of inputs, and no two take the same input types
/// (REQ-BSD-analyzer-028). One that does not is an internal error.
///
/// A function the base set has is a standard function or one its ST sources
/// declare; a program's own function, or a library's, is not.
pub(crate) fn check(base_set: &str, functions: &FunctionEnvironment) -> Result<(), Diagnostic> {
    for (overload, implementations) in functions.overloads() {
        let mut seen: Vec<(Id, Vec<ParameterType>)> = Vec::new();
        for name in implementations {
            let signature = functions
                .get(name)
                .filter(|signature| is_base_set_function(signature))
                .ok_or_else(|| {
                    internal(
                        base_set,
                        format!(
                            "overload {} names {name}, which the base set does not have",
                            overload.name
                        ),
                    )
                })?;
            let inputs = input_types(signature);
            if let Some((first, first_inputs)) = seen.first() {
                if first_inputs.len() != inputs.len() {
                    return Err(internal(
                        base_set,
                        format!(
                            "overload {}: {name} takes {} inputs and {first} takes {}",
                            overload.name,
                            inputs.len(),
                            first_inputs.len()
                        ),
                    ));
                }
            }
            if let Some((other, _)) = seen.iter().find(|(_, other)| *other == inputs) {
                return Err(internal(
                    base_set,
                    format!(
                        "overload {}: {name} and {other} take the same input types",
                        overload.name
                    ),
                ));
            }
            seen.push((name.clone(), inputs));
        }
    }
    Ok(())
}

/// The implementation of the overload whose implementations are
/// `implementations` that a call with the one argument `argument` selects:
/// the one whose input type is the argument's type (REQ-BSD-analyzer-031).
/// `None` when no implementation takes it, or the argument has no type.
pub(crate) fn select(
    types: &TypeEnvironment,
    functions: &FunctionEnvironment,
    implementations: &[Id],
    argument: &Expr,
) -> Option<Id> {
    let argument = argument_type(types, argument)?;
    implementations
        .iter()
        .find(|name| {
            functions
                .get(name)
                .is_some_and(|signature| input_types(signature) == [ParameterType::Type(argument)])
        })
        .cloned()
}

/// The name of the type of `argument` that selects an implementation, for
/// the problem a call with no match reports.
pub(crate) fn argument_type_name(types: &TypeEnvironment, argument: &Expr) -> Option<TypeName> {
    match argument.expr_type.as_ref()? {
        ExprType::Literal(category) => literal_type(category, argument).map(TypeName::from),
        ExprType::Concrete(id) | ExprType::Inferred(id) => operand_name_of(types, *id),
        ExprType::Null | ExprType::Error => None,
    }
}

/// The type of `argument` that selects an implementation:
///
/// - a subrange is its base type, and a type declared as an elementary type
///   is that type, which is the name a value of the type is known by;
/// - an untyped integer literal is a `DINT`, or a `LINT` where its value does
///   not fit a `DINT`, and an untyped real literal is an `LREAL`.
fn argument_type(types: &TypeEnvironment, argument: &Expr) -> Option<TypeId> {
    let name = argument_type_name(types, argument)?;
    let elementary = ElementaryTypeName::try_from(&name.id).ok()?;
    Some(type_id::elementary(&elementary))
}

/// The type an untyped literal of `category` selects by, as `argument`
/// writes it.
fn literal_type(category: &GenericTypeName, argument: &Expr) -> Option<&'static str> {
    match category {
        GenericTypeName::AnyInt | GenericTypeName::UnsignedIntLiteral => {
            Some(if fits_dint(argument) { "DINT" } else { "LINT" })
        }
        GenericTypeName::AnyReal => Some("LREAL"),
        _ => None,
    }
}

/// Whether `argument`, an integer of no declared type, fits a `DINT`. An
/// expression of literals that is not a single literal is a `DINT`.
fn fits_dint(argument: &Expr) -> bool {
    let ExprKind::Const(ConstantKind::IntegerLiteral(literal)) = &argument.kind else {
        return true;
    };
    i128::try_from(literal.value.clone()).is_ok_and(|value| i32::try_from(value).is_ok())
}

/// The types of a function's inputs, in order.
fn input_types(signature: &FunctionSignature) -> Vec<ParameterType> {
    signature
        .parameters
        .iter()
        .filter(|parameter| parameter.is_input_compatible())
        .map(|parameter| parameter.param_type.clone())
        .collect()
}

/// Whether `signature` is a function the base set has: a standard function,
/// or one the base set's ST sources declare.
fn is_base_set_function(signature: &FunctionSignature) -> bool {
    signature.is_stdlib()
        || signature
            .span
            .file_id
            .to_string()
            .starts_with(crate::base_set::SOURCE_FILE_PREFIX)
}

/// An internal error about the base set `base_set`.
fn internal(base_set: &str, message: String) -> Diagnostic {
    Diagnostic::internal_error_at(Label::file(
        FileId::default(),
        format!("base set {base_set}: {message}"),
    ))
}
