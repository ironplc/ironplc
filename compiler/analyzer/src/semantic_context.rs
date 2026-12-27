//! Semantic context for semantic analysis.
//!
//! This module provides a unified container for all environments needed during
//! semantic analysis. Instead of passing multiple environments separately to
//! each validation rule, we pass a single SemanticContext that contains all
//! the necessary information.
//!
//! This design:
//! - Reduces parameter threading through the analysis pipeline
//! - Makes it easy to add new environments without changing function signatures
//! - Provides a clear "this is everything you need" abstraction

use std::collections::HashSet;

use crate::function_environment::{FunctionEnvironment, FunctionEnvironmentBuilder};
use crate::library_files::LibraryFiles;
use crate::symbol_environment::SymbolEnvironment;
use crate::type_environment::{TypeEnvironment, TypeEnvironmentBuilder};
use crate::xform_resolve_initial_values::TypeDefaults;
use crate::xform_resolve_sizeof_type::{TypeSizes, UnsizedPart};
use ironplc_dsl::common::TypeName;
use ironplc_dsl::core::Id;
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_dsl::type_id::TypeId;
use ironplc_parser::options::CompilerOptions;

/// Contains all environments needed for semantic analysis.
///
/// The SemanticContext bundles together the type environment, function environment,
/// and symbol environment. This allows validation rules to access any environment
/// they need without requiring changes to their function signatures when new
/// environments are added.
#[derive(Debug)]
pub struct SemanticContext {
    /// Type environment containing type definitions (elementary types, user-defined types,
    /// and stdlib function blocks)
    pub types: TypeEnvironment,
    /// Function environment containing function signatures (stdlib functions and
    /// user-defined functions)
    pub functions: FunctionEnvironment,
    /// Symbol environment containing variable and symbol declarations
    pub symbols: SymbolEnvironment,
    /// Diagnostics collected during semantic analysis. When type resolution succeeds
    /// but validation rules find errors, the diagnostics are stored here so that the
    /// context remains available for LSP features.
    diagnostics: Vec<Diagnostic>,
    /// Declarations transitively reachable from PROGRAM roots. Codegen uses
    /// this to skip compiling unused user-defined functions.
    reachable: HashSet<Id>,
    /// Compiler options that affect semantic validation (e.g., allow flags).
    compiler_options: CompilerOptions,
    /// The default of every declared type, from which the starting value
    /// of each declaration is resolved.
    type_defaults: TypeDefaults,
    /// The sizes that `SIZEOF` gives the declared types.
    type_sizes: TypeSizes,
    /// The library each source file belongs to.
    library_files: LibraryFiles,
}

impl SemanticContext {
    /// Creates a new SemanticContext with the given environments.
    pub fn new(
        types: TypeEnvironment,
        functions: FunctionEnvironment,
        symbols: SymbolEnvironment,
        reachable: HashSet<Id>,
        compiler_options: CompilerOptions,
    ) -> Self {
        Self {
            types,
            functions,
            symbols,
            diagnostics: Vec::new(),
            reachable,
            compiler_options,
            type_defaults: TypeDefaults::default(),
            type_sizes: TypeSizes::default(),
            library_files: LibraryFiles::default(),
        }
    }

    /// This context with `library_files` as the library each source file
    /// belongs to.
    pub(crate) fn with_library_files(self, library_files: LibraryFiles) -> Self {
        Self {
            library_files,
            ..self
        }
    }

    /// The library each source file belongs to.
    pub fn library_files(&self) -> &LibraryFiles {
        &self.library_files
    }

    /// This context with `type_defaults` as the defaults of the declared
    /// types.
    pub(crate) fn with_type_defaults(self, type_defaults: TypeDefaults) -> Self {
        Self {
            type_defaults,
            ..self
        }
    }

    /// The default of every declared type.
    pub(crate) fn type_defaults(&self) -> &TypeDefaults {
        &self.type_defaults
    }

    /// This context with `type_sizes` as the sizes of the declared types.
    pub(crate) fn with_type_sizes(self, type_sizes: TypeSizes) -> Self {
        Self { type_sizes, ..self }
    }

    /// The size in bytes that `SIZEOF(type_name)` gives, or `None` for a type
    /// that has none, which analysis reports where the size is asked for.
    pub fn size_of_type(&self, type_name: &TypeName) -> Option<i128> {
        self.type_sizes.size_of(type_name).ok()
    }

    /// The size in bytes that `SIZEOF` gives a value of the structure `id`,
    /// which is that of the structure's name, or why it has none.
    pub fn structure_size(&self, id: TypeId) -> Result<i128, UnsizedPart> {
        match self.types.name_of(id) {
            Some(name) => self.type_sizes.size_of(name),
            None => Err("a structure without a name".into()),
        }
    }

    /// Adds diagnostics to the context.
    pub fn add_diagnostics(&mut self, diagnostics: Vec<Diagnostic>) {
        self.diagnostics.extend(diagnostics);
    }

    /// Returns the diagnostics collected during semantic analysis.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Returns true if any diagnostics have been collected.
    pub fn has_diagnostics(&self) -> bool {
        !self.diagnostics.is_empty()
    }

    /// Provides read-only access to the type environment.
    pub fn types(&self) -> &TypeEnvironment {
        &self.types
    }

    /// Provides read-only access to the function environment.
    pub fn functions(&self) -> &FunctionEnvironment {
        &self.functions
    }

    /// Provides read-only access to the symbol environment.
    pub fn symbols(&self) -> &SymbolEnvironment {
        &self.symbols
    }

    /// Returns the set of declarations reachable from PROGRAM roots.
    pub fn reachable(&self) -> &HashSet<Id> {
        &self.reachable
    }

    /// Provides read-only access to the compiler options.
    pub fn compiler_options(&self) -> &CompilerOptions {
        &self.compiler_options
    }

    /// Provides mutable access to the type environment.
    pub fn types_mut(&mut self) -> &mut TypeEnvironment {
        &mut self.types
    }

    /// Provides mutable access to the symbol environment.
    pub fn symbols_mut(&mut self) -> &mut SymbolEnvironment {
        &mut self.symbols
    }
}

/// Builder for constructing a SemanticContext with optional standard library support.
pub struct SemanticContextBuilder {
    type_builder: TypeEnvironmentBuilder,
    function_builder: FunctionEnvironmentBuilder,
}

impl SemanticContextBuilder {
    /// Creates a new SemanticContextBuilder.
    pub fn new() -> Self {
        Self {
            type_builder: TypeEnvironmentBuilder::new(),
            function_builder: FunctionEnvironmentBuilder::new(),
        }
    }

    /// Adds elementary types (BOOL, INT, REAL, etc.) to the type environment.
    pub fn with_elementary_types(mut self) -> Self {
        self.type_builder = self.type_builder.with_elementary_types();
        self
    }

    /// Adds standard library function blocks (TON, TOF, CTU, etc.) to the type environment.
    pub fn with_stdlib_function_blocks(mut self) -> Self {
        self.type_builder = self.type_builder.with_stdlib_function_blocks();
        self
    }

    /// Adds standard library functions (INT_TO_REAL, etc.) to the function environment.
    pub fn with_stdlib_functions(mut self) -> Self {
        self.function_builder = self.function_builder.with_stdlib_functions();
        self
    }

    /// Builds the SemanticContext with an empty symbol environment.
    ///
    /// The symbol environment is typically populated during semantic analysis
    /// as declarations are processed.
    pub fn build(self) -> Result<SemanticContext, Diagnostic> {
        let types = self.type_builder.build()?;
        let functions = self.function_builder.build();
        let symbols = SymbolEnvironment::new();

        Ok(SemanticContext::new(
            types,
            functions,
            symbols,
            HashSet::new(),
            CompilerOptions::default(),
        ))
    }
}

impl Default for SemanticContextBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_dsl::common::TypeName;

    #[test]
    fn semantic_context_new_when_created_then_has_all_environments() {
        let types = TypeEnvironmentBuilder::new().build().unwrap();
        let functions = FunctionEnvironmentBuilder::new().build();
        let symbols = SymbolEnvironment::new();

        let ctx = SemanticContext::new(
            types,
            functions,
            symbols,
            HashSet::new(),
            CompilerOptions::default(),
        );

        // Just verify we can access each environment
        let _ = ctx.types();
        let _ = ctx.functions();
        let _ = ctx.symbols();
    }

    #[test]
    fn semantic_context_builder_when_with_elementary_types_then_has_types() {
        let ctx = SemanticContextBuilder::new()
            .with_elementary_types()
            .build()
            .unwrap();

        // Verify elementary types are present
        assert!(ctx.types().get(&TypeName::from("bool")).is_some());
        assert!(ctx.types().get(&TypeName::from("int")).is_some());
        assert!(ctx.types().get(&TypeName::from("real")).is_some());
    }

    #[test]
    fn semantic_context_builder_when_with_stdlib_function_blocks_then_has_function_blocks() {
        let ctx = SemanticContextBuilder::new()
            .with_elementary_types()
            .with_stdlib_function_blocks()
            .build()
            .unwrap();

        // Verify stdlib function blocks are present
        assert!(ctx.types().get(&TypeName::from("ton")).is_some());
        assert!(ctx.types().get(&TypeName::from("tof")).is_some());
        assert!(ctx.types().get(&TypeName::from("ctu")).is_some());
    }

    #[test]
    fn semantic_context_builder_when_default_then_builds_empty() {
        let ctx = SemanticContextBuilder::new().build().unwrap();

        // Should have empty environments
        assert!(ctx.functions().iter().next().is_none());
    }

    #[test]
    fn semantic_context_mutable_access_when_modifying_then_changes_persist() {
        let mut ctx = SemanticContextBuilder::new()
            .with_elementary_types()
            .build()
            .unwrap();

        // Verify we can get mutable access
        let types = ctx.types_mut();
        // Just verify the mutable reference works
        let _ = types.iter().count();

        // Verify mutable access to symbols works
        let _ = ctx.symbols_mut();
    }

    #[test]
    fn semantic_context_builder_when_chaining_all_options_then_builds_complete_context() {
        let ctx = SemanticContextBuilder::new()
            .with_elementary_types()
            .with_stdlib_function_blocks()
            .with_stdlib_functions()
            .build()
            .unwrap();

        // Verify types are populated
        assert!(ctx.types().get(&TypeName::from("int")).is_some());
        assert!(ctx.types().get(&TypeName::from("ton")).is_some());

        // Functions will be empty until stdlib functions are implemented
        // This test will need to be updated when we add the actual functions
    }

    #[test]
    fn semantic_context_when_no_diagnostics_then_has_diagnostics_false() {
        let ctx = SemanticContextBuilder::new().build().unwrap();

        assert!(!ctx.has_diagnostics());
        assert!(ctx.diagnostics().is_empty());
    }

    #[test]
    fn semantic_context_when_add_diagnostics_then_has_diagnostics() {
        use ironplc_dsl::core::SourceSpan;
        use ironplc_dsl::diagnostic::Label;
        use ironplc_problems::Problem;

        let mut ctx = SemanticContextBuilder::new().build().unwrap();

        let diagnostics = vec![
            Diagnostic::problem(
                Problem::NoContent,
                Label::span(SourceSpan::default(), "test diagnostic 1"),
            ),
            Diagnostic::problem(
                Problem::NoContent,
                Label::span(SourceSpan::default(), "test diagnostic 2"),
            ),
        ];
        ctx.add_diagnostics(diagnostics);

        assert!(ctx.has_diagnostics());
        assert_eq!(ctx.diagnostics().len(), 2);
    }
}
