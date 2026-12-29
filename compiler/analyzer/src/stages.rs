#![allow(clippy::type_complexity)]

//! The compiler as individual stages (to enable testing).

use ironplc_dsl::{
    common::TypeName,
    core::{FileId, Id, SourceSpan},
    diagnostic::{Diagnostic, Label},
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use log::debug;

use crate::{
    ironplc_dsl::common::Library,
    library_files::LibraryFiles,
    result::SemanticResult,
    rule_abstract_not_instantiated, rule_array_element_fb_call_allowed, rule_array_index_range,
    rule_array_initializer_length, rule_array_initializer_type,
    rule_array_subrange_element_allowed, rule_array_subscript_count, rule_array_subscript_operand,
    rule_array_subscript_type, rule_assignment_aggregate_type_compat,
    rule_bit_and_partial_access_range, rule_bit_shift_input_type, rule_bit_type_placement,
    rule_call_input_type, rule_case_label_type, rule_case_radix_label, rule_case_selector_type,
    rule_comparison_operand_type, rule_condition_type, rule_constant_not_written,
    rule_constant_range, rule_decl_struct_element_unique_names, rule_declared_only,
    rule_dotted_enum_value_allowed, rule_edge_input_owner, rule_edge_input_type,
    rule_enable_variable, rule_enum_base_type_allowed, rule_enum_explicit_value_allowed,
    rule_enumeration_values_unique, rule_extends_base_declared, rule_extends_field_duplicated,
    rule_for_control_allowed, rule_for_control_type, rule_for_step_nonzero,
    rule_function_block_call_unsupported, rule_function_block_invocation,
    rule_function_call_declared, rule_function_call_in_out_argument,
    rule_function_call_statement_allowed, rule_function_call_type_check,
    rule_function_call_without_result, rule_function_inputs_common_type,
    rule_function_return_type_allowed, rule_in_out_constant_allowed,
    rule_initializer_field_declared, rule_input_constant_allowed, rule_interface_conformance,
    rule_interface_conversion, rule_keyword_name_allowed, rule_loop_control_inside_loop,
    rule_member_qualifier_allowed, rule_member_qualifier_invalid, rule_method_call_declared,
    rule_mixed_located_var_declarations, rule_no_top_level_var_global,
    rule_operator_operand_type_check, rule_override_signature, rule_persistent_var_owner,
    rule_pou_hierarchy, rule_pou_member_allowed, rule_program_task_definition_exists,
    rule_program_var_hides_global, rule_property_allowed, rule_qualified_name_allowed,
    rule_qualified_name_library, rule_range_limits, rule_real_literal_integer_position,
    rule_real_literal_range, rule_ref_to, rule_return_type_declared, rule_self_reference_context,
    rule_stdlib_type_redefinition, rule_string_encoding_compat, rule_string_length_range,
    rule_string_literal_char_range, rule_struct_initializer_expression_allowed,
    rule_structure_member_address_allowed, rule_subrange_return_type_allowed,
    rule_task_configuration, rule_task_names_unique, rule_temporal_literal_range,
    rule_typed_case_label_allowed, rule_typed_subrange_default_allowed, rule_unary_plus_allowed,
    rule_unsupported_extension, rule_use_declared_enumerated_value, rule_use_declared_field,
    rule_use_declared_symbolic_var, rule_var_decl_const_initialized, rule_var_decl_const_not_fb,
    rule_var_decl_global_const_requires_external_const, rule_var_decl_initializer_type_compat,
    rule_var_external_matches_global, rule_var_temp_fb_instance_allowed,
    rule_variable_length_array, rule_variable_length_array_argument,
    semantic_context::SemanticContext,
    symbol_environment::{ScopeKind, SymbolEnvironment, SymbolKind},
    system_globals::system_globals,
    type_environment::TypeEnvironment,
    xform_bind_call_arguments, xform_fold_constant_expressions, xform_fold_initializer_expressions,
    xform_insert_implicit_conversions, xform_insert_implicit_deref, xform_mark_unwritten_constants,
    xform_remove_unsigned_abs, xform_resolve_adr, xform_resolve_constant_expressions,
    xform_resolve_decl_types, xform_resolve_expr_types, xform_resolve_initial_values,
    xform_resolve_late_bound_expr_kind, xform_resolve_late_bound_type_initializer,
    xform_resolve_library_prefixes,
    xform_resolve_list_variables::{self, ListNames},
    xform_resolve_self_method_calls, xform_resolve_sizeof_type,
    xform_resolve_symbol_and_function_environment, xform_resolve_type_decl_environment,
    xform_toposort_declarations,
};

/// Analyze runs semantic analysis on the set of files as a self-contained and complete unit.
///
/// Returns `Ok((Library, SemanticContext))` containing the type-resolved AST and all type,
/// function, and symbol information gathered during analysis. If any analysis step found
/// errors, they are stored in `context.diagnostics()` rather than causing an `Err` return.
///
/// Returns `Err` only when no sources are provided or when foundational type resolution
/// fails (declaration sorting or type environment building).
pub fn analyze(
    sources: &[&Library],
    options: &CompilerOptions,
) -> Result<(Library, SemanticContext), Vec<Diagnostic>> {
    analyze_with_library_files(sources, &LibraryFiles::default(), options)
}

/// As [`analyze`], for sources some of which belong to a library: a
/// compatibility library or a project loaded alongside. `library_files` says
/// which library each such source file belongs to, and the returned context
/// keeps it ([`SemanticContext::library_files`]).
pub fn analyze_with_library_files(
    sources: &[&Library],
    library_files: &LibraryFiles,
    options: &CompilerOptions,
) -> Result<(Library, SemanticContext), Vec<Diagnostic>> {
    if sources.is_empty() {
        let span = SourceSpan::range(0, 0).with_file_id(&FileId::default());
        return Err(vec![Diagnostic::problem(
            Problem::NoContent,
            Label::span(span, "First location"),
        )]);
    }
    let (library, context) = resolve_types_with_library_files(sources, library_files, options)?;
    let mut context = context.with_library_files(library_files.clone());

    if let Err(diagnostics) = semantic(&library, &context, options) {
        context.add_diagnostics(diagnostics);
    }

    // Record the implicit conversions the backends compile and the language
    // server shows. After the rules, so that a rule checks the operands the
    // program wrote rather than their conversions. See ADR-0056.
    let library = xform_insert_implicit_conversions::apply(library, &context, options);

    // A rule that reads the type the pass records on each literal, so it
    // runs on the library the pass returns. It reads an operand as the
    // program wrote it through the conversion that wraps it.
    if let Err(diagnostics) = rule_constant_range::apply(&library, &context, options) {
        context.add_diagnostics(diagnostics);
    }

    Ok((library, context))
}

/// Runs a transform whose failure discards the whole library.
///
/// The pre-pass library is restored when the transform returns `Err`, so every
/// transformation it had already completed is thrown away with the one that
/// failed. Reserve this for a pass whose output is meaningless when any part
/// of it failed, and prefer [`run_best_effort`].
///
/// The reason the distinction exists is not one failing test. Corpus testing
/// showed what looked like merge-order or file-pairing sensitivity: a source
/// that analyzed cleanly alone failed once merged with unrelated code. The
/// cause was never ordering -- a transform that accumulates diagnostics and
/// then discards its whole result throws away every unrelated resolution it
/// had already completed. A pass that returns `Err` after a user-level
/// diagnostic reintroduces that, so a new pass reports per-declaration
/// problems through `run_best_effort` instead.
fn run_reverting_on_error(
    library: Library,
    diagnostics: &mut Vec<Diagnostic>,
    xform: impl FnOnce(Library) -> Result<Library, Vec<Diagnostic>>,
) -> Library {
    let fallback = library.clone();
    match xform(library) {
        Ok(result) => result,
        Err(errs) => {
            diagnostics.extend(errs);
            fallback
        }
    }
}

/// Runs a transform that reports per-declaration problems without discarding
/// the declarations it did transform.
///
/// `Ok((library, diagnostics))` means "here is the transformed library, and
/// here is what was wrong with parts of it": the transformed library is kept
/// and the diagnostics are collected alongside it. A best-effort pass reserves
/// `Err` for a failure that left it with no library to return at all, which
/// still reverts because there is nothing else to keep.
fn run_best_effort(
    library: Library,
    diagnostics: &mut Vec<Diagnostic>,
    xform: impl FnOnce(Library) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>>,
) -> Library {
    let fallback = library.clone();
    match xform(library) {
        Ok((result, errs)) => {
            diagnostics.extend(errs);
            result
        }
        Err(errs) => {
            diagnostics.extend(errs);
            fallback
        }
    }
}

/// Resolves every declaration's and expression's type (stage 2).
///
/// The library this returns does not yet record implicit conversions: those
/// are inserted by [`analyze`] after the semantic rules, so a backend compiles
/// what [`analyze`] returns.
pub fn resolve_types(
    sources: &[&Library],
    options: &CompilerOptions,
) -> Result<(Library, SemanticContext), Vec<Diagnostic>> {
    resolve_types_with_library_files(sources, &LibraryFiles::default(), options)
}

/// As [`resolve_types`], with the library definitions `library_files`
/// records as activated declaring their entries beside the standard names.
pub(crate) fn resolve_types_with_library_files(
    sources: &[&Library],
    library_files: &LibraryFiles,
    options: &CompilerOptions,
) -> Result<(Library, SemanticContext), Vec<Diagnostic>> {
    let mut diagnostics: Vec<Diagnostic> = vec![];

    // We want to analyze this as a complete set, so we need to join the items together
    // into a single library. Extend owns the item so after this we are free to modify
    // The selected base set's ST sources come first, so that a program's
    // declaration of one of their names is the duplicate.
    let mut library = Library::new();
    for base_set_source in crate::base_set::base_set_sources(options).map_err(|err| vec![err])? {
        library = library.extend(base_set_source);
    }
    for x in sources {
        library = library.extend((*x).clone());
    }

    // Unary plus is a dialect extension. Checked before anything folds a
    // unary plus of a literal into the literal, which would hide it.
    if let Err(mut unary_plus) = rule_unary_plus_allowed::apply(&library, options) {
        diagnostics.append(&mut unary_plus);
    }

    // Hard failure: the standard names are foundational and all subsequent
    // steps depend on them. The selected base set decides which the
    // compilation has (ADR-0074), before any declaration, so that one named
    // like them is a duplicate (P4013, P4016).
    // The activated library definitions declare their entries beside them
    // (REQ-BSD-analyzer-001); one that repeats a name of the base set is a
    // duplicate (REQ-BSD-analyzer-016).
    let (mut type_environment, mut function_environment, mut duplicates) =
        crate::base_set::standard_environments(options, library_files.definitions())
            .map_err(|err| vec![err])?;
    diagnostics.append(&mut duplicates);

    let mut symbol_environment =
        SymbolEnvironment::new().with_bare_globals(options.allow_top_level_var_global);

    // Register the implicit system globals the compilation has.
    for global in system_globals(options) {
        symbol_environment
            .insert_compiler_provided(
                &Id::from(global.name),
                SymbolKind::Variable,
                &ScopeKind::Global,
                type_environment.id_of(&TypeName::from(global.type_name)),
            )
            .map_err(|e| vec![e])?;
    }

    // Record which names are variables of a named global variable list, before
    // any other pass looks a name up.
    let list_names = ListNames::of_library(
        &library,
        library_files,
        options.policy_library_global_conflict,
    );
    // A global variable written with its library (`Tc2_System.PI`) is
    // recorded first, so that the pass after it finds a list's variable
    // written so.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_library_prefixes::apply(lib, &list_names, options)
    });
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_list_variables::apply(lib, &list_names)
    });

    // Resolve SIZEOF of a type's name before any pass that needs a
    // constant's value, so that to each of those the size is a literal.
    let (resolved, type_sizes, sizeof_diagnostics) =
        xform_resolve_sizeof_type::apply(library, options);
    library = resolved;
    diagnostics.extend(sizeof_diagnostics);

    // Resolve constant references in type parameters (STRING lengths, array bounds).
    // Must run before toposort so that concrete integer values are available.
    // Best effort: an unresolvable reference is diagnosed and left as a
    // `Constant`, which is the state reverting would leave every reference in.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_constant_expressions::apply(lib, options)
    });

    // Hard failure: declaration ordering is required for all subsequent transforms.
    // A repeated declaration name survives the sort; the environments built
    // below diagnose it.
    let mut library = xform_toposort_declarations::apply(library)?;

    // Best effort: a repeated type or function block name is diagnosed by
    // the type environment, which keeps the first declaration, so the rest
    // of the library still resolves. `Err` is a declaration that cannot be
    // resolved at all, which still reverts.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_type_decl_environment::apply(lib, &mut type_environment)
    });

    // Best effort: an unresolvable declaration is diagnosed but does not
    // discard the rest of the library's successfully resolved declarations.
    let recoverable_xforms: Vec<
        fn(Library, &mut TypeEnvironment) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>>,
    > = vec![xform_resolve_late_bound_type_initializer::apply];

    for xform in recoverable_xforms {
        library = run_best_effort(library, &mut diagnostics, |lib| {
            xform(lib, &mut type_environment)
        });
    }

    // The type of a variable says whether a name given as its initial value is
    // an enumerated value or an expression. The names of the expressions that
    // the pass above has made are now recorded as the others were.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_library_prefixes::apply(lib, &list_names, options)
    });
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_list_variables::apply(lib, &list_names)
    });

    // Fold constant-expression VAR initializers (e.g. `scaled : LREAL := SCALE*4.0;`)
    // back into ordinary literal initializers, or diagnose. Must run before
    // any other pass touches `InitialValueAssignmentKind::SimpleExpr`.
    // Best effort: a diagnosed initializer is still normalized, so the
    // transformed library must be kept even when diagnostics are present —
    // reverting would leak `SimpleExpr` nodes to later passes.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_fold_initializer_expressions::apply(lib, &type_environment, options)
    });

    // Record the type id each declaration declares, entering types spelled
    // out in place as anonymous types. Runs before the symbol environment
    // is built so that each variable symbol records its declared type id.
    library = run_reverting_on_error(library, &mut diagnostics, |lib| {
        xform_resolve_decl_types::apply(lib, &mut type_environment)
    });

    // Resolve the default of every declared type, from the type ids the
    // declarations now record.
    let type_defaults = xform_resolve_initial_values::TypeDefaults::of(
        &type_environment,
        &library,
        options.policy_default_string_length,
        options.temporal_policies(),
    );

    // Best effort: a repeated declaration name is diagnosed here, by the
    // environments, and the first declaration is kept, so the rest of the
    // library still resolves instead of reverting on the first repeat.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_symbol_and_function_environment::apply(
            lib,
            &mut symbol_environment,
            &mut function_environment,
            &mut type_environment,
        )
    });

    // Hard failure: a base set's overloads name functions it has, which
    // include the functions its ST sources declare, now in the environment
    // (REQ-BSD-analyzer-028). Base sets are IronPLC's own files.
    crate::base_set::overload::check(options.base_set.as_str(), &function_environment)
        .map_err(|err| vec![err])?;

    // Decide what each bare identifier in an expression is: a variable, or an
    // enumerated value. It needs the symbol environment: a name is a variable
    // when the environment resolves it to one the current scope may use,
    // however it is declared (a method's variable, a global, an inherited
    // field, the implicit input of a property accessor). Runs before the
    // passes that need bare names to already be variables.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_late_bound_expr_kind::apply(
            lib,
            &symbol_environment,
            &type_environment,
            &function_environment,
        )
    });

    // Write a call of the enclosing function block's own or inherited method
    // by its bare name as the call through `THIS^` it is, so every later pass
    // treats it as one (REQ-CB-analyzer-069). It needs the symbol
    // environment, as a variable of the name hides the method, and runs after
    // late-bound resolution, before call binding.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_self_method_calls::apply(lib, &symbol_environment, &type_environment)
    });

    // Give TwinCAT `REFERENCE TO` variables their auto-dereferencing semantics
    // (bare reads/writes go through the reference) and lower `__ISVALIDREF`.
    // Runs after late-bound expression resolution (so bare identifiers are
    // already `ExprKind::Variable`) but before call binding
    // and expression typing (so `__ISVALIDREF` is lowered before either sees
    // it as a call to an undeclared function) and before the reference
    // semantic rules. See specs/design/reference-to-twincat.md (PR 2).
    library = run_reverting_on_error(library, &mut diagnostics, |lib| {
        xform_insert_implicit_deref::apply(lib, options)
    });

    // Rewrite the `ADR(x)` address-of operator into `ExprKind::Ref` when
    // `allow_adr` is set. Runs after implicit-deref (so a `REFERENCE TO`
    // operand is not mis-addressed) and before call binding
    // and expression typing (so a recognized `ADR` is not seen as a call to an
    // undeclared function).
    // Best effort: a diagnosed call is lowered to a placeholder, so the
    // transformed library is kept even when diagnostics are present.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_adr::apply(lib, options)
    });

    // Write every call's arguments in normal form: named, in the order the
    // callee declares its parameters, which is the order they are evaluated
    // in (specs/design/call-binding.md). Best effort: a call that does not
    // bind keeps its arguments, and the problem is reported, here for a
    // function call and by the rules for the others.
    let (bound, binding_diagnostics) = xform_bind_call_arguments::apply(
        library,
        &symbol_environment,
        &type_environment,
        &function_environment,
        options,
    );
    library = bound;
    diagnostics.extend(binding_diagnostics);

    // Resolve expression types using the function environment. Best effort:
    // an unqualified enumerated value whose type is ambiguous is diagnosed
    // and left without a type, and the rest of the library keeps its types.
    library = run_best_effort(library, &mut diagnostics, |lib| {
        xform_resolve_expr_types::apply(
            lib,
            &symbol_environment,
            &mut type_environment,
            &function_environment,
            options,
        )
    });

    // The set of declarations reachable from PROGRAM roots, which codegen
    // uses to skip unused functions. Computed now that a call written
    // `Lib.F(args)` is known to call the function `F`: before name
    // resolution it reads as a method call, which is no dependency of its
    // caller. A prefixed call makes the function reachable and closes a
    // recursive cycle (P4005) as an unprefixed call does. It also follows
    // expression typing, which writes a call of a base set's overload as a
    // call of the implementation it selects (ADR-0094), so that an
    // implementation an ST source declares is reachable through the call.
    // The declarations keep the order the first sort gave them.
    let reachable = xform_toposort_declarations::reachable(&library)?;

    // Fold constant binary and unary expressions.
    library = run_reverting_on_error(library, &mut diagnostics, |lib| {
        xform_fold_constant_expressions::apply(lib)
    });

    // ABS of an unsigned value is the value itself; no back end sees it.
    library = run_reverting_on_error(library, &mut diagnostics, |lib| {
        xform_remove_unsigned_abs::apply(lib, &type_environment)
    });

    // Mark every variable the program never writes as CONSTANT, so the
    // semantic rules and codegen see one notion of a constant variable, and
    // record the value each constant holds in the symbol environment.
    // Runs last: it needs bare identifiers resolved to variables, `ADR`
    // rewritten to `Ref`, user functions in the function environment and
    // named arguments made positional. Infallible, so nothing to revert.
    // See specs/design/constant-variable-inference.md.
    let library = xform_mark_unwritten_constants::apply(
        library,
        &type_environment,
        &function_environment,
        &mut symbol_environment,
    );

    // Generate and display useful symbol table information
    debug!("Type Environment:");
    debug!("{type_environment:?}");

    debug!("Symbol Environment:");
    debug!("{symbol_environment:?}");

    let mut context = SemanticContext::new(
        type_environment,
        function_environment,
        symbol_environment,
        reachable,
        *options,
    )
    .with_type_defaults(type_defaults)
    .with_type_sizes(type_sizes);
    context.add_diagnostics(diagnostics);

    Ok((library, context))
}

/// Semantic implements semantic analysis (stage 3).
///
/// Returns `Ok(())` if the library is free of semantic errors.
/// Returns `Err(String)` if the library contains a semantic error.
pub(crate) fn semantic(
    library: &Library,
    context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    let functions: Vec<fn(&Library, &SemanticContext, &CompilerOptions) -> SemanticResult> = vec![
        rule_abstract_not_instantiated::apply,
        rule_array_initializer_length::apply,
        rule_array_initializer_type::apply,
        rule_array_element_fb_call_allowed::apply,
        rule_for_control_allowed::apply,
        rule_array_subrange_element_allowed::apply,
        rule_assignment_aggregate_type_compat::apply,
        rule_decl_struct_element_unique_names::apply,
        rule_declared_only::apply,
        rule_range_limits::apply,
        rule_real_literal_range::apply,
        rule_enable_variable::apply,
        rule_enum_base_type_allowed::apply,
        rule_enum_explicit_value_allowed::apply,
        rule_enumeration_values_unique::apply,
        rule_loop_control_inside_loop::apply,
        rule_extends_base_declared::apply,
        rule_extends_field_duplicated::apply,
        rule_function_block_call_unsupported::apply,
        rule_function_block_invocation::apply,
        rule_function_call_declared::apply,
        rule_function_call_statement_allowed::apply,
        rule_function_call_in_out_argument::apply,
        rule_function_call_type_check::apply,
        rule_function_call_without_result::apply,
        rule_function_inputs_common_type::apply,
        rule_function_return_type_allowed::apply,
        rule_initializer_field_declared::apply,
        rule_interface_conformance::apply,
        rule_interface_conversion::apply,
        rule_keyword_name_allowed::apply,
        rule_dotted_enum_value_allowed::apply,
        rule_qualified_name_allowed::apply,
        rule_qualified_name_library::apply,
        rule_member_qualifier_allowed::apply,
        rule_member_qualifier_invalid::apply,
        rule_method_call_declared::apply,
        rule_program_task_definition_exists::apply,
        rule_program_var_hides_global::apply,
        rule_no_top_level_var_global::apply,
        rule_operator_operand_type_check::apply,
        rule_override_signature::apply,
        rule_task_configuration::apply,
        rule_comparison_operand_type::apply,
        rule_task_names_unique::apply,
        rule_self_reference_context::apply,
        rule_stdlib_type_redefinition::apply,
        rule_string_encoding_compat::apply,
        rule_string_length_range::apply,
        rule_string_literal_char_range::apply,
        rule_temporal_literal_range::apply,
        rule_struct_initializer_expression_allowed::apply,
        rule_subrange_return_type_allowed::apply,
        rule_in_out_constant_allowed::apply,
        rule_input_constant_allowed::apply,
        rule_variable_length_array::apply,
        rule_variable_length_array_argument::apply,
        rule_use_declared_enumerated_value::apply,
        rule_use_declared_field::apply,
        rule_use_declared_symbolic_var::apply,
        rule_return_type_declared::apply,
        rule_unsupported_extension::apply,
        rule_var_decl_const_initialized::apply,
        rule_var_decl_const_not_fb::apply,
        rule_var_decl_initializer_type_compat::apply,
        rule_var_decl_global_const_requires_external_const::apply,
        rule_var_external_matches_global::apply,
        rule_var_temp_fb_instance_allowed::apply,
        rule_mixed_located_var_declarations::apply,
        rule_pou_hierarchy::apply,
        rule_pou_member_allowed::apply,
        rule_property_allowed::apply,
        rule_edge_input_owner::apply,
        rule_edge_input_type::apply,
        rule_persistent_var_owner::apply,
        rule_bit_and_partial_access_range::apply,
        rule_array_index_range::apply,
        rule_array_subscript_count::apply,
        rule_array_subscript_operand::apply,
        rule_array_subscript_type::apply,
        rule_bit_shift_input_type::apply,
        rule_bit_type_placement::apply,
        rule_case_radix_label::apply,
        rule_typed_case_label_allowed::apply,
        rule_structure_member_address_allowed::apply,
        rule_typed_subrange_default_allowed::apply,
        rule_call_input_type::apply,
        rule_case_selector_type::apply,
        rule_case_label_type::apply,
        rule_condition_type::apply,
        rule_for_control_type::apply,
        rule_for_step_nonzero::apply,
        rule_real_literal_integer_position::apply,
        rule_constant_not_written::apply,
        rule_ref_to::apply,
    ];

    let mut all_diagnostics = vec![];
    for func in functions {
        match func(library, context, options) {
            Ok(_) => {
                // Nothing to do here
            }
            Err(diagnostics) => {
                all_diagnostics.extend(diagnostics);
            }
        }
    }

    if !all_diagnostics.is_empty() {
        return Err(all_diagnostics);
    }

    Ok(())
}

#[cfg(test)]
mod edge_input_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod atan2_tests;

#[cfg(test)]
mod base_set_tests;
#[cfg(test)]
mod overload_tests;

#[cfg(test)]
mod bit_type_tests;

#[cfg(test)]
mod boolean_literal_tests;

#[cfg(test)]
mod const_undeclared_type_tests;

#[cfg(test)]
mod integer_conversion_tests;
#[cfg(test)]
mod qualified_call_tests;

#[cfg(test)]
mod real_narrowing_tests;

#[cfg(test)]
mod union_tests;
