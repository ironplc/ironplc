//! Transform that builds the symbol table and function environment.
//!
//! This transform populates:
//! - `SymbolEnvironment`: tracks declarations and scoping (variables, parameters, types, POUs)
//! - `FunctionEnvironment`: tracks function signatures for call validation
//!
//! Function signatures store type names (not resolved types) to allow building
//! complete signatures even when type resolution fails. Types are resolved
//! on-demand during validation via TypeEnvironment.
//!
//! A repeated declaration name is diagnosed here, by the environments: a
//! function repeating a function is `P4016` from the function environment, a
//! type repeating a type is `P2007` and any other pair of global declarations
//! is `P4013` from the symbol environment. A function and a symbol of one
//! name live in different environments, so this transform checks that pair
//! itself. The first declaration is kept and analysis continues on it; the
//! diagnostics are collected rather than aborting the walk.

use ironplc_dsl::{
    common::{
        FunctionReturnType, InitialValueAssignmentKind, Library, ReferenceTarget, TypeName,
        TypeReference, VariableType,
    },
    core::{Id, Located},
    diagnostic::Diagnostic,
    scope::{ScopeBearing, ScopeNode},
    visitor::Visitor,
};
use ironplc_problems::Problem;
use log::debug;
use std::convert::Infallible;

use crate::{
    function_environment::{FunctionEnvironment, FunctionSignature},
    semantic_type::{ParameterType, SemanticFunctionParameter},
    symbol_environment::{
        duplicate_declaration, ScopeKind, ScopePath, ScopeTracker, SymbolEnvironment, SymbolInfo,
        SymbolKind,
    },
    type_environment::TypeEnvironment,
    value_type::reference_name,
};

/// Populates the environments from `lib`. Always keeps the library: the
/// diagnostics are the repeated declaration names, and analysis continues
/// on the first declaration of each.
///
/// A function's or method's result variable records the id of its return
/// type from `type_environment`, which gains a sized string type for a
/// result that is a string of a stated length.
pub fn apply(
    lib: Library,
    symbol_environment: &mut SymbolEnvironment,
    function_environment: &mut FunctionEnvironment,
    type_environment: &mut TypeEnvironment,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    let diagnostics = resolve(
        &lib,
        symbol_environment,
        function_environment,
        Some(type_environment),
    );
    Ok((lib, diagnostics))
}

/// The names that `lib` declares, before any type is known: no symbol has a
/// type id. A repeated name is left for [`apply`] to report.
pub(crate) fn declared_names(lib: &Library) -> SymbolEnvironment {
    let mut names = SymbolEnvironment::new();
    resolve(lib, &mut names, &mut FunctionEnvironment::new(), None);
    names
}

/// Populates the environments from `lib` without a type environment, so
/// result variables record no type id.
#[cfg(test)]
pub fn apply_impl(
    lib: &Library,
    symbol_env: &mut SymbolEnvironment,
    function_env: &mut FunctionEnvironment,
) -> Vec<Diagnostic> {
    resolve(lib, symbol_env, function_env, None)
}

fn resolve(
    lib: &Library,
    symbol_env: &mut SymbolEnvironment,
    function_env: &mut FunctionEnvironment,
    type_env: Option<&mut TypeEnvironment>,
) -> Vec<Diagnostic> {
    let mut resolver = EnvironmentResolver {
        symbol_env,
        function_env,
        type_env,
        scope: ScopeTracker::default(),
        diagnostics: Vec::new(),
    };
    let Ok(()) = resolver.walk(lib);

    debug!("{:?}", resolver.symbol_env);

    resolver.diagnostics
}

struct EnvironmentResolver<'a> {
    symbol_env: &'a mut SymbolEnvironment,
    function_env: &'a mut FunctionEnvironment,
    /// Resolves the return type of a result variable, when given.
    type_env: Option<&'a mut TypeEnvironment>,
    /// The declaration the traversal is currently inside.
    scope: ScopeTracker,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> EnvironmentResolver<'a> {
    fn current_scope(&self) -> ScopeKind {
        self.scope.current()
    }

    /// Keeps the diagnostic an environment returned for a repeated name.
    fn record(&mut self, result: Result<(), Diagnostic>) {
        if let Err(diagnostic) = result {
            self.diagnostics.push(diagnostic);
        }
    }

    /// Declares the implicit result variable `name` of the function or
    /// method `node` that the traversal is about to enter, in that
    /// declaration's own scope. A variable the declaration declares with
    /// the same name replaces it.
    fn declare_result_variable(
        &mut self,
        node: ScopeNode<'_>,
        name: &Id,
        return_type: &FunctionReturnType,
    ) {
        let scope = self.scope.scope_of(&node);
        let type_id = self
            .type_env
            .as_deref_mut()
            .and_then(|types| types.result_type_id(return_type));
        let info =
            SymbolInfo::new(SymbolKind::ResultVariable, scope, name.span()).with_type_id(type_id);
        let result = self.symbol_env.insert_info(name, info);
        self.record(result);
    }

    /// Declares `name` in the global scope. A function already holds the
    /// name in the other environment, so that pair is checked here; every
    /// other repeat is the symbol environment's to report.
    fn declare_global(&mut self, name: &Id, kind: SymbolKind) {
        self.declare_global_symbol(name, SymbolInfo::new(kind, ScopeKind::Global, name.span()));
    }

    /// Declares `name` in the global scope as [`Self::declare_global`]
    /// does, with the symbol `info` describes.
    fn declare_global_symbol(&mut self, name: &Id, info: SymbolInfo) {
        if let Some(function) = self.function_env.get(name) {
            self.diagnostics.push(duplicate_declaration(
                Problem::PouDeclNameDuplicated,
                name,
                function.span.clone(),
            ));
            return;
        }
        let result = self.symbol_env.insert_info(name, info);
        self.record(result);
    }
}

impl<'a> Visitor<Infallible> for EnvironmentResolver<'a> {
    type Value = ();

    /// Pushes the declaration the traversal is entering onto the scope
    /// stack, so the variables it declares are recorded against its own
    /// path rather than the enclosing declaration's.
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        if let ScopeNode::GlobalVariableList(list) = &node {
            self.symbol_env.insert_variable_list(&list.name);
        }
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    // TODO fn visit_program_access_decl

    fn visit_var_decl(
        &mut self,
        node: &ironplc_dsl::common::VarDecl,
    ) -> Result<Self::Value, Infallible> {
        match &node.identifier {
            ironplc_dsl::common::VariableIdentifier::Symbol(id) => {
                let result = self.symbol_env.insert_variable(
                    id,
                    &self.current_scope(),
                    node.var_type.clone(),
                    node.qualifier.clone(),
                    node.type_id,
                    None,
                );
                self.record(result);
            }
            ironplc_dsl::common::VariableIdentifier::Direct(direct) => {
                if let Some(name) = &direct.name {
                    let address = direct.address_assignment.clone();
                    let result = self.symbol_env.insert_variable(
                        name,
                        &self.current_scope(),
                        node.var_type.clone(),
                        node.qualifier.clone(),
                        node.type_id,
                        Some(address),
                    );
                    self.record(result);
                }
            }
        }
        node.recurse_visit(self)
    }

    fn visit_function_declaration(
        &mut self,
        node: &ironplc_dsl::common::FunctionDeclaration,
    ) -> Result<Self::Value, Infallible> {
        // A function without a return type has no result to assign.
        if let Some(return_type) = &node.return_type {
            self.declare_result_variable(node.as_scope_node(), &node.name, return_type);
        }

        // Build function signature for function environment
        // (Functions are tracked in FunctionEnvironment, not SymbolEnvironment)
        // Collect parameters (INPUT, OUTPUT, INOUT variables)
        //
        // A parameter's type is the type its declaration declares, which
        // `xform_resolve_decl_types` records as `VarDecl::type_id`; a name
        // that resolves to no type is kept as written.
        let mut parameters = Vec::new();
        for var_decl in &node.variables {
            if !var_decl.var_type.is_parameter() {
                continue;
            }

            // Get parameter name
            let param_name = match &var_decl.identifier {
                ironplc_dsl::common::VariableIdentifier::Symbol(id) => id.clone(),
                ironplc_dsl::common::VariableIdentifier::Direct(_) => continue,
            };

            // The name the declaration writes the type with. A REF_TO
            // parameter reports TypeReference::Inline from type_name(), so
            // the initializer gives the referenced type, which has no name
            // when it is an inline array of an element type with no name.
            let (written, is_reference) = match var_decl.type_name() {
                TypeReference::Named(type_name) => (Some(type_name), false),
                TypeReference::Inline => match &var_decl.initializer {
                    InitialValueAssignmentKind::Reference(ref_init) => {
                        (written_reference_target(&ref_init.target), true)
                    }
                    // A type spelled in place, such as `ARRAY[*] OF INT`,
                    // has an id and no name.
                    _ => (None, false),
                },
                _ => continue,
            };
            let param_type = match (var_decl.type_id, written) {
                (Some(id), _) => ParameterType::Type(id),
                (None, Some(written)) if is_reference => {
                    ParameterType::Unresolved(reference_name(&written))
                }
                (None, Some(written)) => ParameterType::Unresolved(written),
                (None, None) => continue,
            };

            parameters.push(SemanticFunctionParameter {
                name: param_name,
                param_type,
                is_input: var_decl.var_type == VariableType::Input,
                is_output: var_decl.var_type == VariableType::Output,
                is_inout: var_decl.var_type == VariableType::InOut,
                is_reference,
                is_read_only: var_decl.is_in_out_constant(),
            });
        }

        // Store return type as TypeName (resolve later during validation)
        let return_type = node.return_type.clone();

        // A type, function block, program or configuration already holds
        // the name in the symbol environment: the function repeats it, and
        // that earlier declaration is kept. A function repeating a function
        // is the function environment's own P4016.
        if let Some(existing) = self.symbol_env.find(&node.name, &ScopeKind::Global) {
            if existing.scope == ScopeKind::Global
                && matches!(
                    existing.kind,
                    SymbolKind::Type
                        | SymbolKind::FunctionBlock
                        | SymbolKind::Program
                        | SymbolKind::Configuration
                )
            {
                self.diagnostics.push(duplicate_declaration(
                    Problem::PouDeclNameDuplicated,
                    &node.name,
                    existing.span.clone(),
                ));
                return node.recurse_visit(self);
            }
        }

        // Build and insert function signature
        let signature =
            FunctionSignature::new(node.name.clone(), return_type, parameters, node.name.span());
        let result = self.function_env.insert(signature);
        self.record(result);

        node.recurse_visit(self)
    }

    fn visit_method_declaration(
        &mut self,
        node: &ironplc_dsl::oop::MethodDeclaration,
    ) -> Result<Self::Value, Infallible> {
        // A method without a return type is a procedure: it has no result
        // to assign.
        if let Some(return_type) = &node.return_type {
            self.declare_result_variable(node.as_scope_node(), &node.name, return_type);
        }
        node.recurse_visit(self)
    }

    fn visit_function_block_declaration(
        &mut self,
        node: &ironplc_dsl::common::FunctionBlockDeclaration,
    ) -> Result<Self::Value, Infallible> {
        let name = &node.name.id;
        // The base is the one the type environment records: only a function
        // block the library declares (`rule_extends_base_declared` reports
        // any other), so a name that is not one is no scope on the lookup
        // chain and not `SUPER^`'s type.
        let recorded = self.type_env.as_deref().is_none_or(|types| {
            types
                .id_of(&node.name)
                .and_then(|block| types.base_of(block))
                .is_some()
        });
        let extends = node
            .oop
            .as_ref()
            .and_then(|oop| oop.base.clone())
            .filter(|_| recorded);
        self.declare_global_symbol(
            name,
            SymbolInfo::new(SymbolKind::FunctionBlock, ScopeKind::Global, name.span())
                .with_abstract(node.is_abstract())
                .with_extends(extends),
        );
        let result = node.recurse_visit(self);
        // A property is declared in the block's scope after its variables,
        // so that a property named like a variable is the repeat, as
        // TwinCAT reports it.
        let block_scope = self.scope.scope_of(&node.as_scope_node());
        for property in &node.properties {
            // The property's type is what `THIS^.Prop` reads and writes, so a
            // wrong-typed assignment through it is reported.
            let type_id = self
                .type_env
                .as_deref_mut()
                .and_then(|types| types.result_type_id(&property.property_type));
            let info = SymbolInfo::new(
                SymbolKind::Property,
                block_scope.clone(),
                property.name.span(),
            )
            .with_type_id(type_id);
            let result = self.symbol_env.insert_info(&property.name, info);
            self.record(result);
        }
        result
    }

    fn visit_program_declaration(
        &mut self,
        node: &ironplc_dsl::common::ProgramDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.declare_global(&node.name, SymbolKind::Program);
        node.recurse_visit(self)
    }

    fn visit_configuration_declaration(
        &mut self,
        node: &ironplc_dsl::configuration::ConfigurationDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.declare_global(&node.name, SymbolKind::Configuration);
        node.recurse_visit(self)
    }

    fn visit_interface_declaration(
        &mut self,
        node: &ironplc_dsl::common::InterfaceDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.declare_global(&node.name, SymbolKind::Type);
        node.recurse_visit(self)
    }

    fn visit_data_type_declaration_kind(
        &mut self,
        node: &ironplc_dsl::common::DataTypeDeclarationKind,
    ) -> Result<Self::Value, Infallible> {
        match node {
            ironplc_dsl::common::DataTypeDeclarationKind::Simple(decl) => {
                self.declare_global(&decl.type_name.id, SymbolKind::Type);
            }
            ironplc_dsl::common::DataTypeDeclarationKind::Structure(decl) => {
                self.declare_global(&decl.type_name.id, SymbolKind::Type);
            }
            ironplc_dsl::common::DataTypeDeclarationKind::Enumeration(_) => {
                // Declared by `visit_enumeration_declaration`, which the
                // recursion below reaches and which also records the values.
                // Declaring it here too would report the type as its own
                // repeat.
            }
            ironplc_dsl::common::DataTypeDeclarationKind::Array(decl) => {
                self.declare_global(&decl.type_name.id, SymbolKind::Type);
            }
            ironplc_dsl::common::DataTypeDeclarationKind::Subrange(decl) => {
                self.declare_global(&decl.type_name.id, SymbolKind::Type);
            }
            ironplc_dsl::common::DataTypeDeclarationKind::String(decl) => {
                self.declare_global(&decl.type_name.id, SymbolKind::Type);
            }
            ironplc_dsl::common::DataTypeDeclarationKind::LateBound(_) => {
                // Skip late-bound types for now
            }
            ironplc_dsl::common::DataTypeDeclarationKind::StructureInitialization(decl) => {
                self.declare_global(&decl.type_name.id, SymbolKind::Type);
            }
            ironplc_dsl::common::DataTypeDeclarationKind::Reference(decl) => {
                self.declare_global(&decl.type_name.id, SymbolKind::Type);
            }
        }
        node.recurse_visit(self)
    }

    /// Declares each field of a structure in the scope of its structure
    /// type.
    ///
    /// A field is not declared in the scope the type is declared in. That
    /// is the global scope, and there a field would share one map with the
    /// global variables: a field and a global of one name would replace
    /// each other, and the name would then resolve to whichever was
    /// declared last.
    fn visit_structure_declaration(
        &mut self,
        node: &ironplc_dsl::common::StructureDeclaration,
    ) -> Result<Self::Value, Infallible> {
        let scope = ScopeKind::Named(ScopePath::from(node.type_name.id.clone()));
        for element in &node.elements {
            let result =
                self.symbol_env
                    .insert(&element.name, SymbolKind::StructureElement, &scope);
            self.record(result);
        }
        node.recurse_visit(self)
    }

    fn visit_enumeration_declaration(
        &mut self,
        node: &ironplc_dsl::common::EnumerationDeclaration,
    ) -> Result<Self::Value, Infallible> {
        // Add the enumeration type itself. Its values are recorded with the
        // type, in the type environment.
        self.declare_global(&node.type_name.id, SymbolKind::Type);

        node.recurse_visit(self)
    }

    // TODO should this handle parameters?
}

#[cfg(test)]
mod tests;

/// The name a reference parameter's target is written with, for a
/// parameter whose type did not resolve: the named type, the element type
/// of an inline array, and for a reference spelled in place
/// (`REF_TO REF_TO INT`) the reference name of its own target, so that the
/// parameter is known as `REF_TO REF_TO INT`. `None` when the element type
/// of an inline array target has no name.
fn written_reference_target(target: &ReferenceTarget) -> Option<TypeName> {
    match target {
        ReferenceTarget::Named(type_name) => Some(type_name.clone()),
        ReferenceTarget::Array(subranges) => subranges.type_name.named_type(),
        ReferenceTarget::Reference(spec) => {
            written_reference_target(&spec.target).map(|written| reference_name(&written))
        }
    }
}
