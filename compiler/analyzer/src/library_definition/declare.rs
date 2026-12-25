//! Checking a library definition's entries against their operations, and
//! declaring them in a compilation's environments.
//!
//! An entry runs the operation of the standard function or function block
//! its `operation` names. Before it is declared, it is checked against that
//! operation (REQ-BSD-analyzer-008), so an entry can never disagree with what
//! the compiler emits for it:
//!
//! * a function's inputs are the operation's inputs, one for one, and each
//!   input's type, and the entry's return type, is a type the operation
//!   takes at that place;
//! * a function block's inputs, outputs and internal fields are the
//!   operation's fields, one for one, of the same types.
//!
//! The names are the definition's own, which is what lets one operation
//! serve `IN` and `STR` alike. Code generation numbers a block's fields by
//! position, so the vendor's names reach the operation's fields.

use ironplc_dsl::common::{
    ElementaryTypeName, FunctionReturnType, GenericTypeName, IntegerRef, StringSpecification,
    StringType, TypeName,
};
use ironplc_dsl::core::{FileId, Id, SourceSpan};
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_problems::Problem;

use super::{BlockEntry, EntryType, Field, FunctionEntry, LibraryDefinition};
use crate::function_environment::{FunctionEnvironment, FunctionSignature};
use crate::intermediates::stdlib_function::{get_all_stdlib_functions, get_atan2_function};
use crate::intermediates::stdlib_function_block::{
    counter_at_width, get_all_stdlib_function_blocks, StandardBlock,
};
use crate::semantic_type::{
    FunctionBlockVarType, ParameterType, SemanticFunctionParameter, SemanticType,
};
use crate::standard_function_block::CounterWidth;
use crate::type_environment::TypeEnvironment;
use crate::type_id;

/// Declares the entries of `definition` in `types` and `functions`.
///
/// An entry that does not fit its operation fails the whole definition, as
/// an internal error naming the entry (REQ-BSD-analyzer-008). An entry whose
/// name the compilation already has is not declared, and is reported as a
/// duplicate (REQ-BSD-analyzer-016): P4016 for a function, P4015 for a
/// function block.
pub(crate) fn declare(
    definition: &LibraryDefinition,
    types: &mut TypeEnvironment,
    functions: &mut FunctionEnvironment,
) -> Result<Vec<Diagnostic>, Diagnostic> {
    let internal = |message: String| {
        Diagnostic::internal_error_at(Label::file(
            definition_file(definition),
            format!("library definition {}: {message}", definition.name),
        ))
    };
    let blocks = definition
        .function_blocks
        .iter()
        .map(|entry| block(entry, types).map_err(internal))
        .collect::<Result<Vec<_>, _>>()?;
    let signatures = definition
        .functions
        .iter()
        .map(|entry| function_signature(entry, types).map_err(internal))
        .collect::<Result<Vec<_>, _>>()?;

    let mut duplicates = Vec::new();
    for (entry, block) in definition.function_blocks.iter().zip(blocks) {
        if types.get(&TypeName::from(entry.name.as_str())).is_some() {
            duplicates.push(duplicate(
                definition,
                Problem::StdlibTypeRedefinition,
                "function block",
                &entry.name,
            ));
        } else {
            types.insert_standard_block(&entry.name, block);
        }
    }
    for (entry, signature) in definition.functions.iter().zip(signatures) {
        if functions.insert(signature).is_err() {
            duplicates.push(duplicate(
                definition,
                Problem::FunctionDeclNameDuplicated,
                "function",
                &entry.name,
            ));
        }
    }
    Ok(duplicates)
}

/// The file a diagnostic about `definition` names: the definition, by the
/// name its library has.
fn definition_file(definition: &LibraryDefinition) -> FileId {
    FileId::from_string(&definition.name)
}

fn duplicate(
    definition: &LibraryDefinition,
    problem: Problem,
    kind: &str,
    name: &str,
) -> Diagnostic {
    Diagnostic::problem(
        problem,
        Label::file(
            definition_file(definition),
            format!(
                "Library {} declares the {kind} {name}, which the compilation already has",
                definition.name
            ),
        ),
    )
    .with_context("library", &definition.name)
    .with_context(kind, &name.to_string())
}

/// The signature of a function entry, once it is checked against its
/// operation (REQ-BSD-analyzer-008). A base set's entries are checked so too.
pub(crate) fn function_signature(
    entry: &FunctionEntry,
    types: &mut TypeEnvironment,
) -> Result<FunctionSignature, String> {
    let fail = |message: String| format!("function {}: {message}", entry.name);
    let operation = get_all_stdlib_functions()
        .into_iter()
        .chain(std::iter::once(get_atan2_function()))
        .find(|signature| {
            signature.builtin_function.is_some()
                && signature
                    .name
                    .original()
                    .eq_ignore_ascii_case(&entry.operation)
        })
        .ok_or_else(|| fail(format!("no operation `{}`", entry.operation)))?;

    let operands: Vec<&SemanticFunctionParameter> = operation
        .parameters
        .iter()
        .filter(|parameter| parameter.is_input)
        .collect();
    let fits_count = entry.inputs.len() == operands.len()
        || (operation.is_extensible && entry.inputs.len() > operands.len());
    if !fits_count {
        return Err(fail(format!(
            "has {} inputs, and {} takes {}",
            entry.inputs.len(),
            entry.operation,
            operands.len()
        )));
    }
    for (position, input) in entry.inputs.iter().enumerate() {
        // An extensible operation takes its further inputs at its last
        // input's type.
        let operand = operands[position.min(operands.len() - 1)];
        if !takes(&operand.param_type, &input.field_type) {
            return Err(fail(format!(
                "input {} is {}, which {} does not take there",
                input.name, input.field_type, entry.operation
            )));
        }
    }
    let result = match &operation.return_type {
        Some(FunctionReturnType::Named(name)) => parameter_type(name),
        _ => None,
    };
    if !result.is_some_and(|result| takes(&result, &entry.returns)) {
        return Err(fail(format!(
            "returns {}, which {} does not return",
            entry.returns, entry.operation
        )));
    }

    let mut parameters = Vec::new();
    for input in &entry.inputs {
        parameters.push(SemanticFunctionParameter {
            name: Id::from(input.name.as_str()),
            param_type: ParameterType::Type(type_of(&input.field_type, types).ok_or_else(
                || {
                    fail(format!(
                        "input {} has no type {}",
                        input.name, input.field_type
                    ))
                },
            )?),
            is_input: true,
            is_output: false,
            is_inout: false,
            is_reference: false,
            is_read_only: false,
        });
    }
    Ok(FunctionSignature {
        name: Id::from(entry.name.as_str()),
        return_type: Some(return_type(&entry.returns)),
        parameters,
        span: SourceSpan::builtin(),
        is_extensible: false,
        max_inputs: None,
        builtin_function: operation.builtin_function,
    })
}

/// Whether an operation whose operand or result is `operand` takes a value
/// of the entry's type `entry` there: a type of its generic category, or its
/// own elementary type.
fn takes(operand: &ParameterType, entry: &EntryType) -> bool {
    let elementary = match entry {
        EntryType::Elementary(name) => ElementaryTypeName::try_from(&Id::from(name.as_str())).ok(),
        EntryType::SizedString { wide: false, .. } => Some(ElementaryTypeName::STRING),
        EntryType::SizedString { wide: true, .. } => Some(ElementaryTypeName::WSTRING),
    };
    let Some(elementary) = elementary else {
        return false;
    };
    match operand {
        ParameterType::Generic(category) => category.is_compatible_with(&elementary),
        ParameterType::Type(id) => *id == type_id::elementary(&elementary),
        ParameterType::Unresolved(_) => false,
    }
}

/// The operand type the tables write as `name`: a generic category or an
/// elementary type.
fn parameter_type(name: &TypeName) -> Option<ParameterType> {
    if let Ok(category) = GenericTypeName::try_from(&name.id) {
        return Some(ParameterType::Generic(category));
    }
    ElementaryTypeName::try_from(&name.id)
        .ok()
        .map(|elementary| ParameterType::Type(type_id::elementary(&elementary)))
}

/// The id of the entry type `entry`: an elementary type's, or a new sized
/// string type's.
fn type_of(entry: &EntryType, types: &mut TypeEnvironment) -> Option<ironplc_dsl::type_id::TypeId> {
    match entry {
        EntryType::Elementary(name) => types.id_of(&TypeName::from(name.as_str())),
        EntryType::SizedString { wide, length } => {
            let elementary =
                types.id_of(&TypeName::from(if *wide { "WSTRING" } else { "STRING" }))?;
            let attributes = crate::type_attributes::TypeAttributes::new(SemanticType::String {
                max_len: Some(*length),
                char_width: if *wide {
                    ironplc_container::CharWidth::Wide
                } else {
                    ironplc_container::CharWidth::Narrow
                },
            });
            Some(types.insert_sized_string(elementary, attributes))
        }
    }
}

/// The return type a program sees for an entry that returns `entry`.
fn return_type(entry: &EntryType) -> FunctionReturnType {
    match entry {
        EntryType::Elementary(name) => FunctionReturnType::Named(TypeName::from(name.as_str())),
        EntryType::SizedString { wide, length } => {
            let spec = StringSpecification {
                width: if *wide {
                    StringType::WString
                } else {
                    StringType::String
                },
                length: Some(IntegerRef::Literal(ironplc_dsl::common::Integer {
                    span: SourceSpan::builtin(),
                    value: *length,
                })),
                keyword_span: SourceSpan::builtin(),
            };
            if *wide {
                FunctionReturnType::WString(spec)
            } else {
                FunctionReturnType::String(spec)
            }
        }
    }
}

/// The standard block of a function block entry, once it is checked against
/// its operation.
fn block(entry: &BlockEntry, types: &TypeEnvironment) -> Result<StandardBlock, String> {
    let fail = |message: String| format!("function block {}: {message}", entry.name);
    let operation = operation_block(entry, types).ok_or_else(|| {
        fail(match &entry.width {
            Some(width) => format!("no operation `{}` counting in {width}", entry.operation),
            None => format!("no operation `{}`", entry.operation),
        })
    })?;

    let fields: Vec<(&Field, FunctionBlockVarType)> = entry
        .inputs
        .iter()
        .map(|field| (field, FunctionBlockVarType::Input))
        .chain(
            entry
                .outputs
                .iter()
                .map(|field| (field, FunctionBlockVarType::Output)),
        )
        .chain(
            entry
                .internals
                .iter()
                .map(|field| (field, FunctionBlockVarType::Internal)),
        )
        .collect();
    if fields.len() != operation.fields.len() {
        return Err(fail(format!(
            "has {} fields, and {} has {}",
            fields.len(),
            entry.operation,
            operation.fields.len()
        )));
    }
    let mut declared = Vec::new();
    for ((field, var_type), operand) in fields.iter().zip(&operation.fields) {
        let field_type = match &field.field_type {
            EntryType::Elementary(name) => types
                .get(&TypeName::from(name.as_str()))
                .map(|attributes| attributes.representation.clone()),
            EntryType::SizedString { .. } => None,
        };
        if *var_type != operand.var_type || field_type.as_ref() != Some(&operand.field_type) {
            return Err(fail(format!(
                "field {} is not {}'s field {} of its type",
                field.name, entry.operation, operand.name
            )));
        }
        declared.push((field.name.as_str(), operand.field_type.clone(), *var_type));
    }
    let identity = operation
        .attributes
        .standard_block
        .ok_or_else(|| fail(format!("{} is not a standard block", entry.operation)))?;
    Ok(
        crate::intermediates::stdlib_function_block::build_function_block(
            identity,
            &entry.name,
            &declared,
        ),
    )
}

/// The standard block whose operation a function block entry runs: the
/// block its `operation` names, or for a counter with a `width`, that
/// counter counting in the width.
fn operation_block(entry: &BlockEntry, types: &TypeEnvironment) -> Option<StandardBlock> {
    match &entry.width {
        None => get_all_stdlib_function_blocks()
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&entry.operation))
            .map(|(_, block)| block),
        Some(width) => {
            let counter_width = match width.to_uppercase().as_str() {
                "INT" => CounterWidth::Int,
                "DINT" => CounterWidth::Dint,
                "LINT" => CounterWidth::Lint,
                "UDINT" => CounterWidth::Udint,
                "ULINT" => CounterWidth::Ulint,
                "WORD" => CounterWidth::Word,
                _ => return None,
            };
            let counts_in = types.get(&TypeName::from(width.as_str()))?;
            counter_at_width(
                &entry.operation,
                counter_width,
                counts_in.representation.clone(),
            )
        }
    }
}
