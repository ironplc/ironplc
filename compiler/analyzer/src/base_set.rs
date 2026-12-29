//! The standard functions and function blocks a compilation has.
//!
//! They are the names of the analyzer's tables that the selected base set
//! keeps (ADR-0074, `specs/design/base-sets-and-library-definitions.md`),
//! plus the names every base set has: the `__` compiler intrinsics, and
//! `SIZEOF` with `allow_sizeof`, and `LOWER_BOUND` and `UPPER_BOUND` with
//! `allow_variable_length_arrays`.
//!
//! The base set also decides whether `CONCAT` and the comparisons are
//! extensible, and its ST sources declare the vendor functions and data
//! types the target has with no library reference whose names are not the
//! tables' ([`base_set_sources`]).

use ironplc_base_sets::{BaseSet, Edition};
use ironplc_dsl::{
    common::Library,
    core::FileId,
    diagnostic::{Diagnostic, Label},
};
use ironplc_parser::options::CompilerOptions;

use crate::{
    function_environment::{FunctionEnvironment, FunctionEnvironmentBuilder},
    intermediates::{
        operator_function_form::two_input_comparison_signatures,
        stdlib_function::{
            get_all_stdlib_functions, get_array_bound_functions, get_atan2_function,
            get_compiler_intrinsic_functions, get_sizeof_function, get_two_input_concat_function,
        },
        stdlib_function_block::{get_all_stdlib_function_blocks, get_int_counter_names},
    },
    library_definition::{self, DefinitionError, LibraryDefinition},
    type_environment::{TypeEnvironment, TypeEnvironmentBuilder},
};

pub(crate) mod overload;

/// The start of the file id of a base set's ST source, which tells a function
/// the base set declares from a program's own.
pub(crate) const SOURCE_FILE_PREFIX: &str = "base-sets/";

/// The environments [`standard_environments`] builds, and the duplicates
/// it found.
type StandardEnvironments = (TypeEnvironment, FunctionEnvironment, Vec<Diagnostic>);

/// Builds the type environment, with the elementary types and the standard
/// function blocks, and the function environment, with the standard
/// functions, that the selected base set and the activated library
/// definitions `definitions` give a compilation.
///
/// A definition that does not load, or whose entry does not fit its
/// operation, fails the compilation with an internal error. An entry whose
/// name the base set keeps is returned as a duplicate and not declared.
pub(crate) fn standard_environments(
    options: &CompilerOptions,
    definitions: &[String],
) -> Result<StandardEnvironments, Diagnostic> {
    let base_set = BaseSet::bundled(options.base_set).map_err(|err| {
        Diagnostic::internal_error_at(Label::file(FileId::default(), err.to_string()))
    })?;

    let mut types = TypeEnvironmentBuilder::new()
        .with_elementary_types()
        .with_bit_type(options.allow_bit_type)
        .build()?;
    for (name, block) in get_all_stdlib_function_blocks() {
        if base_set.keeps(name) {
            types.insert_standard_block(name, block);
        }
    }
    for (name, block) in get_int_counter_names() {
        if keeps_edition_3_name(&base_set, name) {
            types.insert_standard_block(name, block);
        }
    }

    let mut functions = FunctionEnvironmentBuilder::new().build();
    let intrinsics = get_compiler_intrinsic_functions();
    for signature in get_all_stdlib_functions() {
        let kept = base_set.keeps(signature.name.original())
            || intrinsics.iter().any(|i| i.name == signature.name);
        if kept {
            functions.insert(signature)?;
        }
    }
    let atan2 = get_atan2_function();
    if keeps_edition_3_name(&base_set, atan2.name.original()) {
        functions.insert(atan2)?;
    }
    if options.allow_sizeof {
        functions.insert(get_sizeof_function())?;
    }
    if options.allow_variable_length_arrays {
        for signature in get_array_bound_functions() {
            functions.insert(signature)?;
        }
    }

    // CODESYS and TwinCAT declare CONCAT with two inputs, where IEC 61131-3
    // declares it extensible (REQ-CB-analyzer-056).
    if !base_set.extensible_concat() {
        replace_if_kept(&mut functions, get_two_input_concat_function());
    }
    // GT, GE, EQ, LE and LT take two inputs where the base set's comparisons
    // are not extensible (REQ-KF-analyzer-012).
    if !base_set.extensible_compare() {
        for signature in two_input_comparison_signatures() {
            replace_if_kept(&mut functions, signature);
        }
    }

    // A base set's entries replace the tables' declarations of names it
    // keeps (ADR-0078), checked against their operations as a library
    // definition's are (REQ-BSD-analyzer-021).
    declare_entries(&base_set, &mut types, &mut functions)?;

    // A base set's overloads stand for functions it has (ADR-0094). Their
    // names are declared here, before any declaration of the program's, so
    // that one named like them is a duplicate (REQ-BSD-analyzer-033); they
    // are checked once the base set's ST sources are declared.
    overload::declare(&base_set, &mut functions)?;

    let mut duplicates = Vec::new();
    for name in definitions {
        let definition = LibraryDefinition::bundled(name)
            .unwrap_or_else(|| {
                Err(DefinitionError {
                    definition: name.clone(),
                    message: "no bundled definition has this name".to_string(),
                })
            })
            .map_err(|err| {
                Diagnostic::internal_error_at(Label::file(FileId::default(), err.to_string()))
            })?;
        duplicates.extend(library_definition::declare(
            &definition,
            &mut types,
            &mut functions,
        )?);
    }

    Ok((types, functions, duplicates))
}

/// Replaces the tables' declaration of each function the base set gives an
/// entry. An entry that does not parse, does not fit its operation, or names
/// a function the base set does not keep is an internal error: base sets are
/// IronPLC's own files.
fn declare_entries(
    base_set: &BaseSet,
    types: &mut TypeEnvironment,
    functions: &mut FunctionEnvironment,
) -> Result<(), Diagnostic> {
    let internal = |message: String| {
        Diagnostic::internal_error_at(Label::file(
            FileId::default(),
            format!("base set {}: {message}", base_set.name()),
        ))
    };
    for table in base_set.functions() {
        let entry = library_definition::function_entry(table).map_err(internal)?;
        if !base_set.keeps(&entry.name) {
            return Err(internal(format!(
                "function {} has an entry but is not kept",
                entry.name
            )));
        }
        let signature = library_definition::function_signature(&entry, types).map_err(internal)?;
        functions.replace(signature);
    }
    Ok(())
}

/// Parses the ST sources of the selected base set, each as a library of its
/// own, in the order the base set lists them. A source that is not bundled
/// or does not parse fails the compilation with an internal error: they are
/// IronPLC's own files.
pub(crate) fn base_set_sources(options: &CompilerOptions) -> Result<Vec<Library>, Diagnostic> {
    let name = options.base_set;
    let internal =
        |message: String| Diagnostic::internal_error_at(Label::file(FileId::default(), message));
    let base_set = BaseSet::bundled(name).map_err(|err| internal(err.to_string()))?;
    // `--base-set` selects a base set under any dialect, and a source that
    // declares `TIME` must parse under one that keeps the name a keyword. The
    // program's own files still parse under the program's options.
    let options = &CompilerOptions {
        allow_time_as_function_name: true,
        ..*options
    };
    base_set
        .sources()
        .iter()
        .map(|file| {
            let text = name
                .source(file)
                .ok_or_else(|| internal(format!("base set {name} bundles no source {file}")))?;
            let file_id = FileId::from_string(&format!("{SOURCE_FILE_PREFIX}{name}/{file}"));
            ironplc_parser::parse_program(text, &file_id, options).map_err(|err| {
                internal(format!(
                    "base set {name} source {file} does not parse: {err:?}"
                ))
            })
        })
        .collect()
}

/// Whether the base set keeps a name only Edition 3's tables declare.
fn keeps_edition_3_name(base_set: &BaseSet, name: &str) -> bool {
    base_set.edition() == Edition::Ed3 && base_set.keeps(name)
}

/// Replaces a function's declaration, if the compilation has the function.
fn replace_if_kept(
    functions: &mut FunctionEnvironment,
    signature: crate::function_environment::FunctionSignature,
) {
    if functions.get(&signature.name).is_some() {
        functions.replace(signature);
    }
}

/// The names of the functions and function blocks an edition's tables
/// declare, upper case, outside the `__` intrinsics. A base set keeps only
/// these (REQ-BSD-analyzer-006).
#[cfg(test)]
pub(crate) fn edition_names(edition: Edition) -> Vec<String> {
    let intrinsics = get_compiler_intrinsic_functions();
    let mut names: Vec<String> = get_all_stdlib_functions()
        .iter()
        .filter(|signature| !intrinsics.iter().any(|i| i.name == signature.name))
        .map(|signature| signature.name.original().to_uppercase())
        .chain(
            get_all_stdlib_function_blocks()
                .iter()
                .map(|(name, _)| name.to_uppercase()),
        )
        .collect();
    if edition == Edition::Ed3 {
        names.push(get_atan2_function().name.original().to_uppercase());
        names.extend(
            get_int_counter_names()
                .iter()
                .map(|(name, _)| name.to_uppercase()),
        );
    }
    names
}

#[cfg(test)]
mod tests;
