//! Implements a project consisting of one or more files. A project
//! responds to messages (that is, the language server protocol).
//!
//! The trait enables easy testing of the language server protocol integration.

use std::path::{Path, PathBuf};

use ironplc_analyzer::{
    stages::analyze_with_library_files, CleanAnalysis, LibraryFiles, SemanticContext,
};
use ironplc_dsl::{
    common::Library,
    core::{FileId, SourceSpan},
    diagnostic::{Diagnostic, Label},
};
use ironplc_ir::lowered::Program;
use ironplc_parser::{options::CompilerOptions, token::Token, tokenize_program};
use ironplc_problems::Problem;
use ironplc_sources::{
    libraries::CompatLibrary, FileAccess, FileType, LibraryName, Source, SourceProject,
};
use log::{debug, trace};

/// A compatibility library whose text the caller fetched and parsed itself,
/// one file at a time (the playground, see `REQ-CL-playground-001`).
#[derive(Clone, Debug)]
pub struct PreparsedLibrary {
    /// The library's name, as the bundled registry knows it (`Tc2_System`).
    pub name: LibraryName,
    /// The file the declarations were parsed from. Their spans name it.
    pub file_id: FileId,
    /// The declarations.
    pub library: Library,
}

/// What one semantic analysis of a project made.
struct Analyzed {
    /// Every problem parsing, analysis and lowering reported; empty when the
    /// project is clean.
    diagnostics: Vec<Diagnostic>,
    /// The semantic context, when type resolution succeeded.
    context: Option<SemanticContext>,
    /// The analyzed library, when type resolution succeeded.
    library: Option<Library>,
    /// The lowered program, when analysis reported nothing and lowering
    /// expressed every construct.
    program: Option<Program>,
}

/// The library each source file of an analysis belongs to: the files of each
/// compatibility library, bundled or pre-parsed, and the files each project
/// brought; the activated library definitions; and the libraries each of
/// them references, from a library's manifest or a project's `.plcproj`.
fn library_files(
    source_project: &SourceProject,
    loaded_libraries: &[CompatLibrary],
    preparsed_libraries: &[PreparsedLibrary],
) -> LibraryFiles {
    let mut files = LibraryFiles::new();
    for loaded in loaded_libraries {
        for file in &loaded.files {
            files.insert(file.clone(), &loaded.manifest.name);
        }
        for reference in &loaded.manifest.library_references {
            files.insert_reference(
                &loaded.manifest.name,
                &reference.name,
                reference.namespace.as_deref(),
            );
        }
    }
    for preparsed in preparsed_libraries {
        files.insert(preparsed.file_id.clone(), preparsed.name.as_str());
    }
    for (file, project) in source_project.file_projects() {
        files.insert(file.clone(), project);
    }
    for (project, references) in source_project.project_references() {
        for reference in references {
            files.insert_reference(
                project,
                reference.name.as_str(),
                reference.namespace.as_deref(),
            );
        }
    }
    for definition in source_project.activated_definitions() {
        files.activate_definition(definition.as_str());
    }
    files
}

/// Runs semantic analysis on the given source project and compiler options,
/// then lowers a clean analysis.
///
/// This is the shared implementation used by both [`FileBackedProject`] and
/// [`MemoryBackedProject`]. It parses each source into a library, merges them,
/// runs the analyzer, and, when nothing reported a problem, lowers the
/// analyzed library, so that a construct the compiler cannot generate yet is
/// reported without generating code (REQ-LOW-project-004).
///
/// `preparsed_libraries` are compatibility libraries the caller already parsed,
/// injected alongside the ones the bundled registry loads. They exist for hosts
/// that cannot read the registry from disk -- the playground fetches its
/// library text over HTTP -- and are treated identically once loaded.
fn run_semantic_analysis(
    source_project: &mut SourceProject,
    compiler_options: &CompilerOptions,
    preparsed_libraries: &[PreparsedLibrary],
) -> Analyzed {
    let mut all_libraries: Vec<&Library> = vec![];
    let mut all_diagnostics: Vec<Diagnostic> = vec![];

    // Load the activated compatibility libraries first. Any that fail to load
    // (an unshipped name or malformed manifest) contribute a diagnostic but do
    // not prevent the rest of analysis. These declarations are injected ahead
    // of user source (base stdlib -> library -> user) and merge as ordinary
    // source: a user declaration of the same name in the same scope is a
    // duplicate, not an override (`REQ-CL-analyzer-007`).
    let (loaded_libraries, compat_diagnostics) = source_project.load_activated_libraries();
    all_diagnostics.extend(compat_diagnostics);
    let library_files = library_files(source_project, &loaded_libraries, preparsed_libraries);
    let compat_libraries: Vec<Library> = loaded_libraries
        .into_iter()
        .map(|loaded| loaded.library)
        .chain(preparsed_libraries.iter().map(|pre| pre.library.clone()))
        .collect();

    // The sources in a deterministic order, with each project's task files
    // gathered into one configuration (REQ-TTF-sources-008).
    let source_libraries = source_project.libraries();
    all_diagnostics.extend(source_libraries.diagnostics.iter().cloned());
    let any_source_failed_to_parse = source_libraries.any_failed;
    all_libraries.extend(source_libraries.all());

    // Nothing parsed, and parsing is why. Analysis of an empty set reports
    // `NoContent` (P9002), which is true but useless here: the syntax error
    // already collected says exactly what is wrong, and stacking an
    // internal-flavored code on top of it only adds noise. A project with no
    // sources at all still falls through to analysis, which is the case
    // `NoContent` exists to report. Partial failure is unaffected -- analysis
    // runs on whatever did parse.
    if all_libraries.is_empty() && any_source_failed_to_parse {
        return Analyzed {
            diagnostics: all_diagnostics,
            context: None,
            library: None,
            program: None,
        };
    }

    // Activation order: the compatibility libraries precede user source in the
    // merge (the base stdlib is seeded inside `analyze`).
    let analyze_input: Vec<&Library> = compat_libraries
        .iter()
        .chain(all_libraries.iter().copied())
        .collect();

    match analyze_with_library_files(&analyze_input, &library_files, compiler_options) {
        Ok((library, context)) => {
            debug!("Semantic analysis completed {context:?}");
            all_diagnostics.extend(context.diagnostics().iter().cloned());
            let program = if all_diagnostics.is_empty() {
                lower(&library, &context, &mut all_diagnostics)
            } else {
                None
            };
            Analyzed {
                diagnostics: all_diagnostics,
                context: Some(context),
                library: Some(library),
                program,
            }
        }
        Err(diagnostics) => {
            debug!("Semantic analysis errored {diagnostics:?}");
            all_diagnostics.extend(diagnostics);
            Analyzed {
                diagnostics: all_diagnostics,
                context: None,
                library: None,
                program: None,
            }
        }
    }
}

/// The lowered program of `library`, analyzed with `context`, which holds no
/// diagnostics; otherwise `None`, with what lowering reported added to
/// `diagnostics`.
fn lower(
    library: &Library,
    context: &SemanticContext,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Program> {
    let Ok(analysis) = CleanAnalysis::new(library, context) else {
        diagnostics.push(Diagnostic::internal_error());
        return None;
    };
    match ironplc_lowering::lower(&analysis) {
        Ok(program) => Some(program),
        Err(lowering) => {
            debug!("Lowering reported {lowering:?}");
            diagnostics.extend(lowering);
            None
        }
    }
}

/// A project consisting of one or more files.
///
/// The project acts is akin to an interface for interacting with the compiler
/// for one or more files.
pub trait Project {
    /// Initialize
    fn initialize(&mut self, dir: &Path) -> Vec<Diagnostic>;

    /// Initialize from multiple directories, merging all discovered files
    /// into one compilation unit (unlike calling `initialize` once per
    /// directory, which would discard the previous directory's files).
    ///
    /// Default implementation delegates to `initialize` for a single
    /// directory, or does nothing for zero directories -- sufficient for
    /// implementors (e.g. `MemoryBackedProject`) that don't have a
    /// meaningful multi-directory story.
    fn initialize_many(&mut self, dirs: &[&Path]) -> Vec<Diagnostic> {
        match dirs {
            [] => vec![],
            [dir] => self.initialize(dir),
            _ => vec![Diagnostic::problem(
                Problem::NoContent,
                Label::span(
                    SourceSpan::default(),
                    "This project implementation does not support multiple directories",
                ),
            )],
        }
    }

    /// Updates the text for a document.
    fn change_text_document(&mut self, file_id: &FileId, content: String);

    /// Requests tokens for the file.
    fn tokenize(&self, file_id: &FileId) -> (Vec<Token>, Vec<Diagnostic>);

    /// Requests semantic analysis for the project, and lowers a clean
    /// analysis.
    ///
    /// Analysis goes as far as it can and returns every diagnostic that
    /// parsing, analysis and lowering produced — an empty vector means the
    /// project is clean. The analyzed artifacts are cached and available
    /// through `semantic_context()`, `analyzed_library()` and
    /// `lowered_program()`.
    fn semantic(&mut self) -> Vec<Diagnostic>;

    /// Gets the semantic context from the last analysis.
    ///
    /// Returns `Some` when the last call to `semantic()` succeeded in building
    /// type, function, and symbol environments — even if analysis reported
    /// validation diagnostics. Returns `None` only if `semantic()`
    /// has not been called or if foundational type resolution failed.
    fn semantic_context(&self) -> Option<&SemanticContext>;

    /// Gets the analyzed library from the last semantic analysis.
    ///
    /// Returns `Some` when the analyzer's type resolution phase succeeded,
    /// producing a merged and resolved library. Returns `None` if `semantic()`
    /// has not been called or if foundational type resolution failed.
    fn analyzed_library(&self) -> Option<&Library>;

    /// Gets the lowered program from the last semantic analysis.
    ///
    /// Returns `Some` when the last call to `semantic()` reported nothing,
    /// so that lowering expressed every construct of the project. `compile`
    /// passes it to the backend rather than lowering again
    /// (REQ-LOW-project-005).
    fn lowered_program(&self) -> Option<&Program>;

    /// Gets the sources that are the project.
    fn sources(&self) -> Vec<&Source>;

    fn sources_mut(&mut self) -> Vec<&mut Source>;

    fn find(&self, file_id: &FileId) -> Option<&Source>;
}

/// A project is a collection of files used together as a single unit.
pub struct FileBackedProject {
    /// The underlying source project
    source_project: SourceProject,
    /// Parse options for this project
    compiler_options: CompilerOptions,
    /// Cached semantic context from the last successful analysis
    semantic_context: Option<SemanticContext>,
    /// Cached analyzed library from the last successful analysis
    analyzed_library: Option<Library>,
    /// Cached lowered program from the last clean analysis
    lowered_program: Option<Program>,
}

impl Default for FileBackedProject {
    fn default() -> Self {
        Self::new()
    }
}

impl FileBackedProject {
    pub fn new() -> Self {
        FileBackedProject {
            source_project: SourceProject::new(),
            compiler_options: CompilerOptions::default(),
            semantic_context: None,
            analyzed_library: None,
            lowered_program: None,
        }
    }

    pub fn with_options(compiler_options: CompilerOptions) -> Self {
        FileBackedProject {
            source_project: SourceProject::with_options(compiler_options),
            compiler_options,
            semantic_context: None,
            analyzed_library: None,
            lowered_program: None,
        }
    }

    /// Loads the project `paths` name, with the libraries its project files
    /// reference and those in `libraries` active. Returns it with every
    /// diagnostic loading produced, reading only what `access` allows (see [`ironplc_sources::loading::load`]).
    pub fn load(
        paths: &[PathBuf],
        compiler_options: CompilerOptions,
        libraries: &[LibraryName],
        ignored_libraries: &[LibraryName],
        access: &FileAccess,
    ) -> (Self, Vec<Diagnostic>) {
        let (source_project, diagnostics) = ironplc_sources::loading::load(
            paths,
            compiler_options,
            libraries,
            ignored_libraries,
            access,
        );
        let project = FileBackedProject {
            source_project,
            ..Self::with_options(compiler_options)
        };
        (project, diagnostics)
    }

    pub fn get(&self, file_id: &FileId) -> Option<&Source> {
        self.source_project.get_source(file_id)
    }

    /// Activate the named compatibility libraries (replacing any current set).
    ///
    /// Activation is out of band — it never modifies source — and comes only
    /// from an explicit channel such as a `--library` request.
    pub fn set_activated_libraries(&mut self, names: Vec<LibraryName>) {
        self.source_project.set_activated_libraries(names);
    }

    /// Name the library references that discovering a project directory
    /// ignores (`REQ-CL-sources-010`), as `--ignore-library`
    /// and the project's `ironplc.toml` ask.
    pub fn set_ignored_libraries(&mut self, names: Vec<LibraryName>) {
        self.source_project.set_ignored_libraries(names);
    }

    /// Load the activated compatibility libraries from the bundled registry.
    ///
    /// Returns each library's declarations to inject ahead of user source,
    /// plus one diagnostic per library that could not be loaded.
    pub fn load_activated_libraries(&self) -> (Vec<CompatLibrary>, Vec<Diagnostic>) {
        self.source_project.load_activated_libraries()
    }

    /// Records that the source file `file_id` came from the project named
    /// `project`, a project loaded alongside the others (`REQ-CL-sources-009`).
    pub fn set_file_project(&mut self, file_id: FileId, project: &str) {
        self.source_project.set_file_project(file_id, project);
    }
}

impl Project for FileBackedProject {
    /// Create a new project from the files in the specified directory.
    fn initialize(&mut self, dir: &Path) -> Vec<Diagnostic> {
        self.source_project.initialize_from_directory(dir)
    }

    /// Create a new project from the files in multiple directories,
    /// merged into one compilation unit.
    fn initialize_many(&mut self, dirs: &[&Path]) -> Vec<Diagnostic> {
        self.source_project.initialize_from_directories(dirs)
    }

    fn change_text_document(&mut self, file_id: &FileId, content: String) {
        trace!(
            "Change text document sources initial length is {}",
            self.source_project.len()
        );

        self.source_project.add_source(file_id.clone(), content);

        trace!(
            "Change text document sources new length is {}",
            self.source_project.len()
        );
    }

    fn tokenize(&self, file_id: &FileId) -> (Vec<Token>, Vec<Diagnostic>) {
        let source = self.source_project.get_source(file_id);

        match source {
            Some(src) => tokenize_program(src.as_string(), file_id, &self.compiler_options, 0, 0),
            None => (
                vec![],
                vec![Diagnostic::problem(
                    Problem::NoContent,
                    Label::span(SourceSpan::default(), "No documents to tokenize"),
                )],
            ),
        }
    }

    fn semantic(&mut self) -> Vec<Diagnostic> {
        self.semantic_context = None;
        self.analyzed_library = None;
        self.lowered_program = None;
        let analyzed = run_semantic_analysis(&mut self.source_project, &self.compiler_options, &[]);
        self.semantic_context = analyzed.context;
        self.analyzed_library = analyzed.library;
        self.lowered_program = analyzed.program;
        analyzed.diagnostics
    }

    fn semantic_context(&self) -> Option<&SemanticContext> {
        self.semantic_context.as_ref()
    }

    fn analyzed_library(&self) -> Option<&Library> {
        self.analyzed_library.as_ref()
    }

    fn lowered_program(&self) -> Option<&Program> {
        self.lowered_program.as_ref()
    }

    fn sources(&self) -> Vec<&Source> {
        self.source_project.sources()
    }

    fn sources_mut(&mut self) -> Vec<&mut Source> {
        self.source_project.sources_mut()
    }

    fn find(&self, file_id: &FileId) -> Option<&Source> {
        self.source_project.get_source(file_id)
    }
}

/// An in-memory project that never touches the filesystem.
///
/// This is the project implementation for the MCP server and other contexts
/// where source text is supplied directly rather than read from disk.
pub struct MemoryBackedProject {
    /// The underlying source project
    source_project: SourceProject,
    /// Parse options for this project
    compiler_options: CompilerOptions,
    /// Cached semantic context from the last successful analysis
    semantic_context: Option<SemanticContext>,
    /// Cached analyzed library from the last successful analysis
    analyzed_library: Option<Library>,
    /// Cached lowered program from the last clean analysis
    lowered_program: Option<Program>,
    /// Compatibility libraries the caller parsed itself, injected ahead of
    /// user source alongside any the bundled registry loads.
    preparsed_libraries: Vec<PreparsedLibrary>,
}

impl MemoryBackedProject {
    /// Creates a new empty in-memory project with the given compiler options.
    pub fn new(compiler_options: CompilerOptions) -> Self {
        MemoryBackedProject {
            source_project: SourceProject::with_options(compiler_options),
            compiler_options,
            semantic_context: None,
            analyzed_library: None,
            lowered_program: None,
            preparsed_libraries: Vec::new(),
        }
    }

    /// Adds a source to the project by name and content.
    ///
    /// The `file_id` identifies the source in diagnostics. If a source with
    /// the same `file_id` already exists, it is replaced.
    pub fn add_source(&mut self, file_id: FileId, content: String) {
        self.source_project.add_source(file_id, content);
    }

    /// Adds a source whose file type is supplied rather than derived from the
    /// `file_id`'s extension.
    ///
    /// For content that never had a filename -- the playground editor's buffer
    /// -- where the caller detects the type from the content itself (see
    /// [`ironplc_sources::FileType::from_content`]).
    pub fn add_source_with_file_type(
        &mut self,
        file_id: FileId,
        content: String,
        file_type: FileType,
    ) {
        self.source_project
            .add_source_with_file_type(file_id, content, file_type);
    }

    /// Activate the named compatibility libraries (replacing any current set).
    pub fn set_activated_libraries(&mut self, names: Vec<LibraryName>) {
        self.source_project.set_activated_libraries(names);
    }

    /// Supply compatibility libraries the caller already parsed (replacing any
    /// current set).
    ///
    /// [`set_activated_libraries`](Self::set_activated_libraries) loads library
    /// text from the bundled registry on disk, which a wasm host cannot reach.
    /// The playground fetches that text over HTTP and parses it itself
    /// (`REQ-CL-playground-001`); the result arrives here. Both sets are
    /// injected ahead of user source, registry-loaded first.
    pub fn set_preparsed_libraries(&mut self, libraries: Vec<PreparsedLibrary>) {
        self.preparsed_libraries = libraries;
    }

    /// Records that the source `file_id` belongs to the project named
    /// `project`, so a library prefix on a type name may name it.
    pub fn set_file_project(&mut self, file_id: FileId, project: &str) {
        self.source_project.set_file_project(file_id, project);
    }
}

impl Project for MemoryBackedProject {
    fn initialize(&mut self, _dir: &Path) -> Vec<Diagnostic> {
        vec![Diagnostic::problem(
            Problem::NoContent,
            Label::span(
                SourceSpan::default(),
                "MemoryBackedProject does not support directory initialization",
            ),
        )]
    }

    fn change_text_document(&mut self, file_id: &FileId, content: String) {
        self.source_project.add_source(file_id.clone(), content);
    }

    fn tokenize(&self, file_id: &FileId) -> (Vec<Token>, Vec<Diagnostic>) {
        let source = self.source_project.get_source(file_id);

        match source {
            Some(src) => tokenize_program(src.as_string(), file_id, &self.compiler_options, 0, 0),
            None => (
                vec![],
                vec![Diagnostic::problem(
                    Problem::NoContent,
                    Label::span(SourceSpan::default(), "No documents to tokenize"),
                )],
            ),
        }
    }

    fn semantic(&mut self) -> Vec<Diagnostic> {
        self.semantic_context = None;
        self.analyzed_library = None;
        self.lowered_program = None;
        let analyzed = run_semantic_analysis(
            &mut self.source_project,
            &self.compiler_options,
            &self.preparsed_libraries,
        );
        self.semantic_context = analyzed.context;
        self.analyzed_library = analyzed.library;
        self.lowered_program = analyzed.program;
        analyzed.diagnostics
    }

    fn semantic_context(&self) -> Option<&SemanticContext> {
        self.semantic_context.as_ref()
    }

    fn analyzed_library(&self) -> Option<&Library> {
        self.analyzed_library.as_ref()
    }

    fn lowered_program(&self) -> Option<&Program> {
        self.lowered_program.as_ref()
    }

    fn sources(&self) -> Vec<&Source> {
        self.source_project.sources()
    }

    fn sources_mut(&mut self) -> Vec<&mut Source> {
        self.source_project.sources_mut()
    }

    fn find(&self, file_id: &FileId) -> Option<&Source> {
        self.source_project.get_source(file_id)
    }
}

#[cfg(test)]
mod test {
    use ironplc_dsl::core::FileId;
    use ironplc_parser::options::{CompilerOptions, Dialect};
    use std::path::Path;

    use super::{FileBackedProject, LibraryName, MemoryBackedProject, Problem, Project};

    #[test]
    fn change_text_document_when_overwrite_then_one_file() {
        let mut project = FileBackedProject::default();
        project.change_text_document(&FileId::default(), "AAA".to_owned());
        project.change_text_document(&FileId::default(), "BBB".to_owned());
        assert_eq!(1, project.sources().len());
    }

    #[test]
    fn compilation_set_when_empty_then_ok() {
        let project = FileBackedProject::default();
        assert_eq!(0, project.sources().len());
    }

    // -----------------------------------------------------------------
    // Compatibility-library activation.
    // -----------------------------------------------------------------

    /// The extensions `Tc2_System`'s declarations use: a top-level
    /// `VAR_GLOBAL`, and a constant as `T_MaxString`'s length.
    fn library_options() -> CompilerOptions {
        CompilerOptions {
            allow_top_level_var_global: true,
            allow_constant_initializer_expressions: true,
            allow_constant_type_params: true,
            ..CompilerOptions::default()
        }
    }

    const PI_PROGRAM: &str =
        "FUNCTION_BLOCK FB_Angle VAR d2r : LREAL := PI/180.0; END_VAR END_FUNCTION_BLOCK";

    #[test]
    fn semantic_when_library_not_activated_then_pi_undefined() {
        let mut project = MemoryBackedProject::new(library_options());
        project.add_source(FileId::from_string("main.st"), PI_PROGRAM.to_owned());

        // Dormant by default: PI does not resolve without activation.
        let result = project.semantic();
        assert!(!result.is_empty());
    }

    #[test]
    fn semantic_when_tc2_system_activated_then_pi_resolves() {
        let mut project = MemoryBackedProject::new(library_options());
        project.set_activated_libraries(vec![LibraryName::from("Tc2_System")]);
        project.add_source(FileId::from_string("main.st"), PI_PROGRAM.to_owned());

        // Activating Tc2_System injects the global PI, so the initializer folds.
        let result = project.semantic();
        assert!(
            result.is_empty(),
            "expected clean analysis, got: {:?}",
            result
        );
    }

    /// End-to-end (Phase 2): activation comes *only* from a discovered
    /// `.plcproj`'s library reference -- no `--library` flag and no source-level
    /// directive -- yet `PI` resolves and the initializer folds.
    #[test]
    fn semantic_when_plcproj_references_tc2_system_then_pi_resolves() {
        use std::fs;
        use tempfile::TempDir;

        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("main.st"), PI_PROGRAM).unwrap();
        fs::write(
            dir.path().join("proj.plcproj"),
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="main.st" />
    <PlaceholderReference Include="Tc2_System">
      <DefaultResolution>Tc2_System, * (Beckhoff Automation GmbH)</DefaultResolution>
      <Namespace>Tc2_System</Namespace>
    </PlaceholderReference>
  </ItemGroup>
</Project>"#,
        )
        .unwrap();

        let mut project = FileBackedProject::with_options(library_options());
        let errors = project.initialize(dir.path());
        assert!(errors.is_empty(), "unexpected discovery errors: {errors:?}");

        // The .plcproj reference alone activated Tc2_System.
        let result = project.semantic();
        assert!(
            result.is_empty(),
            "expected clean analysis, got: {:?}",
            result
        );
    }

    /// The diagnostics of a project whose `.plcproj` references `Tc2_Math`
    /// with the namespace `Maths`, and whose one file calls `call`.
    fn semantic_with_tc2_math_as_maths(call: &str) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
        use std::fs;
        use tempfile::TempDir;

        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("main.st"),
            format!("PROGRAM main VAR a : LREAL; END_VAR a := {call}; END_PROGRAM"),
        )
        .unwrap();
        fs::write(
            dir.path().join("proj.plcproj"),
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="main.st" />
    <PlaceholderReference Include="Tc2_Math">
      <DefaultResolution>Tc2_Math, * (Beckhoff Automation GmbH)</DefaultResolution>
      <Namespace>Maths</Namespace>
    </PlaceholderReference>
  </ItemGroup>
</Project>"#,
        )
        .unwrap();

        let mut project =
            FileBackedProject::with_options(CompilerOptions::from_dialect(Dialect::TwinCat));
        let errors = project.initialize(dir.path());
        assert!(errors.is_empty(), "unexpected discovery errors: {errors:?}");
        project.semantic()
    }

    /// `REQ-CL-analyzer-019`: the `<Namespace>` of a `.plcproj` reference is
    /// the prefix the project's source writes for the library.
    #[test]
    fn semantic_when_plcproj_namespace_differs_from_library_name_then_namespace_is_prefix() {
        let result = semantic_with_tc2_math_as_maths("Maths.LTRUNC(2.8)");

        assert!(result.is_empty(), "expected clean analysis: {result:?}");
    }

    /// `REQ-CL-analyzer-020`: the library's name is then not the prefix.
    #[test]
    fn semantic_when_plcproj_namespace_differs_from_library_name_then_name_is_reported() {
        let result = semantic_with_tc2_math_as_maths("Tc2_Math.LTRUNC(2.8)");

        let codes: Vec<_> = result.iter().map(|d| d.code.as_str()).collect();
        assert_eq!(codes, ["P2048"]);
    }

    const TC2_MATH_PROGRAM: &str =
        "PROGRAM main VAR a : LREAL; b : LREAL; c : LREAL; d : LREAL; e : LREAL; END_VAR \
         a := LTRUNC(2.8); b := LMOD(400.56, 360.0); c := MODABS(-400.56, 360.0); d := FRAC(2.8); \
         e := FLOOR(-2.8); END_PROGRAM";

    #[test]
    fn semantic_when_tc2_math_activated_then_all_five_functions_resolve() {
        let mut project = MemoryBackedProject::new(library_options());
        project.set_activated_libraries(vec![LibraryName::from("Tc2_Math")]);
        project.add_source(FileId::from_string("main.st"), TC2_MATH_PROGRAM.to_owned());

        let result = project.semantic();
        assert!(
            result.is_empty(),
            "expected clean analysis, got: {:?}",
            result
        );
    }

    #[test]
    fn semantic_when_bare_source_then_tc2_math_functions_undefined() {
        let mut project = MemoryBackedProject::new(library_options());
        project.add_source(FileId::from_string("main.st"), TC2_MATH_PROGRAM.to_owned());

        // Reference-activated only: dormant with no project context and no
        // explicit activation.
        let result = project.semantic();
        assert!(!result.is_empty());
    }

    /// `REQ-CL-analyzer-007`: a user-defined function named `LTRUNC` is a
    /// duplicate of the activated library's, not an override of it.
    #[test]
    fn semantic_when_user_function_named_like_library_function_then_duplicate() {
        let mut project = MemoryBackedProject::new(library_options());
        project.set_activated_libraries(vec![LibraryName::from("Tc2_Math")]);
        project.add_source(
            FileId::from_string("main.st"),
            "FUNCTION LTRUNC : LREAL VAR_INPUT IN : LREAL; END_VAR LTRUNC := 123.0; END_FUNCTION \
             PROGRAM main VAR a : LREAL; END_VAR a := LTRUNC(2.8); END_PROGRAM"
                .to_owned(),
        );

        let result = project.semantic();
        assert!(
            result
                .iter()
                .any(|d| d.code == Problem::FunctionDeclNameDuplicated.code()),
            "expected P4016 for the duplicated library function, got: {result:?}"
        );
    }

    #[test]
    fn semantic_when_unshipped_library_activated_then_diagnostic() {
        let mut project = MemoryBackedProject::new(library_options());
        project.set_activated_libraries(vec![LibraryName::from("DoesNotExist")]);
        project.add_source(
            FileId::from_string("main.st"),
            "FUNCTION_BLOCK FB VAR x : INT; END_VAR END_FUNCTION_BLOCK".to_owned(),
        );

        let result = project.semantic();
        let diagnostics = result;
        assert!(
            diagnostics.iter().any(|d| d.code == "P6011"),
            "expected P6011 naming the missing library, got: {diagnostics:?}"
        );
    }

    // -----------------------------------------------------------------
    // Pre-parsed compatibility libraries (the playground's path: library
    // text arrives over HTTP, so the on-disk registry is unreachable).
    // -----------------------------------------------------------------

    const LIB_FUNCTION: &str =
        "FUNCTION LIB_DOUBLE : LREAL VAR_INPUT IN : LREAL; END_VAR LIB_DOUBLE := IN * 2.0; \
         END_FUNCTION";
    const CALLS_LIB_FUNCTION: &str =
        "PROGRAM main VAR a : LREAL; END_VAR a := LIB_DOUBLE(2.0); END_PROGRAM";

    fn parse_library(source: &str) -> super::PreparsedLibrary {
        let file_id = FileId::from_string("lib.st");
        let library = ironplc_sources::parse_source(
            ironplc_sources::FileType::StructuredText,
            source,
            &file_id,
            &CompilerOptions::default(),
        )
        .expect("fixture library must parse");
        super::PreparsedLibrary {
            name: LibraryName::from("Lib"),
            file_id,
            library,
        }
    }

    #[test]
    fn semantic_when_preparsed_library_supplied_then_its_function_resolves() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        project.set_preparsed_libraries(vec![parse_library(LIB_FUNCTION)]);
        project.add_source(
            FileId::from_string("main.st"),
            CALLS_LIB_FUNCTION.to_owned(),
        );

        let result = project.semantic();
        assert!(
            result.is_empty(),
            "expected clean analysis, got: {:?}",
            result
        );
    }

    #[test]
    fn semantic_when_no_preparsed_library_then_its_function_undefined() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        project.add_source(
            FileId::from_string("main.st"),
            CALLS_LIB_FUNCTION.to_owned(),
        );

        let result = project.semantic();
        assert!(!result.is_empty());
    }

    /// `REQ-CL-analyzer-007` holds for pre-parsed libraries too: the
    /// playground's path merges them exactly as the CLI merges bundled ones,
    /// so a redeclared library function is a duplicate in both.
    #[test]
    fn semantic_when_user_function_named_like_preparsed_library_function_then_duplicate() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        project.set_preparsed_libraries(vec![parse_library(LIB_FUNCTION)]);
        project.add_source(
            FileId::from_string("main.st"),
            format!("{LIB_FUNCTION} {CALLS_LIB_FUNCTION}"),
        );

        let result = project.semantic();
        assert!(
            result
                .iter()
                .any(|d| d.code == Problem::FunctionDeclNameDuplicated.code()),
            "expected P4016 for the duplicated library function, got: {result:?}"
        );
    }

    // -----------------------------------------------------------------
    // What analysis does when parsing produced nothing to analyze.
    // -----------------------------------------------------------------

    /// A syntax error is a complete explanation on its own. Analysis of the
    /// empty set would add `NoContent` (P9002) on top of it -- an
    /// internal-flavored code that tells the user nothing they don't already
    /// know from the syntax error -- so analysis is skipped instead.
    #[test]
    fn semantic_when_every_source_fails_to_parse_then_no_content_not_reported() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        project.add_source(
            FileId::from_string("bad.st"),
            "PROGRAM END_PROGRAM".to_owned(),
        );

        let result = project.semantic();
        assert!(!result.is_empty());
        assert!(
            !result.iter().any(|d| d.code == "P9002"),
            "the syntax error explains itself; P9002 is noise: {result:?}"
        );
    }

    /// The case P9002 exists for: nothing to analyze, and no parse failure to
    /// explain why.
    #[test]
    fn semantic_when_no_sources_then_no_content_reported() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());

        let result = project.semantic();
        assert!(
            result.iter().any(|d| d.code == "P9002"),
            "expected P9002 for an empty project, got: {result:?}"
        );
    }

    /// Partial failure is unaffected: whatever parsed is still analyzed, so a
    /// real problem in the good file surfaces alongside the syntax error.
    #[test]
    fn semantic_when_one_of_two_sources_fails_to_parse_then_other_still_analyzed() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        project.add_source(
            FileId::from_string("bad.st"),
            "PROGRAM END_PROGRAM".to_owned(),
        );
        project.add_source(
            FileId::from_string("good.st"),
            "PROGRAM main VAR x : INT; END_VAR x := undeclared_var; END_PROGRAM".to_owned(),
        );

        let result = project.semantic();
        assert!(
            result.len() >= 2,
            "expected the syntax error AND the semantic error, got: {result:?}"
        );
        assert!(project.analyzed_library().is_some());
    }

    #[test]
    fn tokenize_when_has_other_file_then_error() {
        let mut project = FileBackedProject::default();
        project.change_text_document(&FileId::default(), "AAA".to_owned());
        let res = project.tokenize(&FileId::from_string("abc"));
        assert!(!res.1.is_empty());
    }

    #[test]
    fn semantic_when_source_is_not_valid_then_returns_diagnostics() {
        let mut project = FileBackedProject::default();
        project.change_text_document(&FileId::default(), "AAA".to_owned());

        let result = project.semantic();

        assert!(!result.is_empty());
    }

    #[test]
    fn semantic_when_validation_error_then_context_cached() {
        let mut project = FileBackedProject::default();
        // Valid type declaration with an inverted subrange (semantic error)
        let content = "TYPE\nINVALID_RANGE : INT(10..-10);\nEND_TYPE";
        let file_id = FileId::from_string("test.st");
        project.change_text_document(&file_id, content.to_owned());

        let result = project.semantic();

        assert!(!result.is_empty());
        assert!(project.semantic_context().is_some());
    }

    // Regression test for a real non-determinism bug (see the GitHub issue
    // this fixes): sources used to be merged in HashMap iteration order,
    // which is randomized per-process, so the same multi-file project could
    // produce different (spuriously failing) semantic analysis results on
    // different runs of the identical binary. Sources are now sorted by
    // FileId before merging, so the combined library's element order --
    // and therefore the analysis result -- no longer depends on either
    // insertion order or hash-seed randomness.
    #[test]
    fn run_semantic_analysis_when_sources_inserted_out_of_order_then_merges_in_sorted_order() {
        use ironplc_dsl::common::LibraryElementKind;
        use ironplc_sources::SourceProject;

        fn element_names(source_project: &mut SourceProject) -> Vec<String> {
            let analyzed =
                super::run_semantic_analysis(source_project, &CompilerOptions::default(), &[]);
            let library = analyzed.library.unwrap();
            library
                .elements
                .iter()
                .map(|element| match element {
                    LibraryElementKind::FunctionBlockDeclaration(fb) => fb.name.to_string(),
                    other => panic!("unexpected element: {other:?}"),
                })
                .collect()
        }

        // Two otherwise-identical projects, differing only in the order the
        // same three files were inserted. Independent declarations (no
        // reference between them) have no required relative order, but the
        // merge must still be a deterministic function of FileId, not of
        // insertion order or (pre-fix) HashMap hash-seed randomness -- so
        // both must produce the exact same result.
        let mut forward = SourceProject::new();
        forward.add_source(
            FileId::from_string("a_file.st"),
            "FUNCTION_BLOCK FB_A\nEND_FUNCTION_BLOCK".to_owned(),
        );
        forward.add_source(
            FileId::from_string("m_file.st"),
            "FUNCTION_BLOCK FB_M\nEND_FUNCTION_BLOCK".to_owned(),
        );
        forward.add_source(
            FileId::from_string("z_file.st"),
            "FUNCTION_BLOCK FB_Z\nEND_FUNCTION_BLOCK".to_owned(),
        );

        let mut reverse = SourceProject::new();
        reverse.add_source(
            FileId::from_string("z_file.st"),
            "FUNCTION_BLOCK FB_Z\nEND_FUNCTION_BLOCK".to_owned(),
        );
        reverse.add_source(
            FileId::from_string("m_file.st"),
            "FUNCTION_BLOCK FB_M\nEND_FUNCTION_BLOCK".to_owned(),
        );
        reverse.add_source(
            FileId::from_string("a_file.st"),
            "FUNCTION_BLOCK FB_A\nEND_FUNCTION_BLOCK".to_owned(),
        );

        assert_eq!(element_names(&mut forward), element_names(&mut reverse));
    }

    // XML source handling (empty-library, parse errors) is owned and tested by
    // `ironplc_sources::source`; this crate only routes file content there.

    // MemoryBackedProject tests

    #[test]
    fn memory_add_source_when_valid_then_source_available() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let file_id = FileId::from_string("main.st");
        project.add_source(file_id.clone(), "PROGRAM Main END_PROGRAM".to_owned());

        assert_eq!(1, project.sources().len());
        assert!(project.find(&file_id).is_some());
    }

    #[test]
    fn memory_add_source_when_overwrite_then_one_source() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let file_id = FileId::from_string("main.st");
        project.add_source(file_id.clone(), "AAA".to_owned());
        project.add_source(file_id, "BBB".to_owned());

        assert_eq!(1, project.sources().len());
    }

    #[test]
    fn memory_semantic_when_valid_program_then_ok() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let content = r#"
PROGRAM Main
VAR
  x : INT;
END_VAR
  x := 1;
END_PROGRAM

CONFIGURATION config
  RESOURCE resource1 ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM program1 WITH plc_task : Main;
  END_RESOURCE
END_CONFIGURATION
"#;
        project.add_source(FileId::from_string("main.st"), content.to_owned());

        let result = project.semantic();
        assert!(result.is_empty());
    }

    #[test]
    fn memory_semantic_when_syntax_error_then_diagnostics() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        project.add_source(
            FileId::from_string("bad.st"),
            "PROGRAM END_PROGRAM".to_owned(),
        );

        let result = project.semantic();
        assert!(!result.is_empty());
    }

    #[test]
    fn memory_semantic_when_semantic_error_then_diagnostics_with_context() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let content = "TYPE\nINVALID_RANGE : INT(10..-10);\nEND_TYPE";
        project.add_source(FileId::from_string("test.st"), content.to_owned());

        let result = project.semantic();
        assert!(!result.is_empty());
        assert!(project.semantic_context().is_some());
    }

    #[test]
    fn memory_tokenize_when_valid_then_tokens() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let file_id = FileId::from_string("main.st");
        project.add_source(file_id.clone(), "PROGRAM Main END_PROGRAM".to_owned());

        let (tokens, diagnostics) = project.tokenize(&file_id);
        assert!(!tokens.is_empty());
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn memory_tokenize_when_missing_file_then_error() {
        let project = MemoryBackedProject::new(CompilerOptions::default());
        let (tokens, diagnostics) = project.tokenize(&FileId::from_string("missing.st"));

        assert!(tokens.is_empty());
        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn memory_initialize_when_called_then_returns_error() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let diagnostics = project.initialize(Path::new("/some/dir"));

        assert!(!diagnostics.is_empty());
    }

    // -----------------------------------------------------------------
    // Multi-directory initialization.
    // -----------------------------------------------------------------

    // Multi-directory merge semantics (clearing once, per-directory failures,
    // zero directories) are owned and tested by
    // `ironplc_sources::project::initialize_from_directories`; this test only
    // proves `initialize_many` wires through to it.
    #[test]
    fn file_backed_initialize_many_when_two_directories_then_merges_both() {
        use std::fs;
        use tempfile::TempDir;

        let dir1 = TempDir::new().unwrap();
        fs::write(dir1.path().join("a.st"), "PROGRAM A\nEND_PROGRAM").unwrap();

        let dir2 = TempDir::new().unwrap();
        fs::write(dir2.path().join("b.st"), "PROGRAM B\nEND_PROGRAM").unwrap();

        let mut project = FileBackedProject::default();
        let diagnostics = project.initialize_many(&[dir1.path(), dir2.path()]);

        assert!(diagnostics.is_empty());
        assert_eq!(project.sources().len(), 2);
    }

    #[test]
    fn memory_initialize_many_when_multiple_directories_then_returns_error() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let diagnostics =
            project.initialize_many(&[Path::new("/some/dir"), Path::new("/other/dir")]);

        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn memory_change_text_document_when_called_then_adds_source() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let file_id = FileId::from_string("main.st");
        project.change_text_document(&file_id, "PROGRAM Main END_PROGRAM".to_owned());

        assert_eq!(1, project.sources().len());
    }

    #[test]
    fn memory_semantic_when_with_dialect_then_uses_options() {
        let options = CompilerOptions::from_dialect(Dialect::Rusty);
        let mut project = MemoryBackedProject::new(options);
        let content = r#"
// C-style comment (allowed in Rusty dialect)
PROGRAM Main
VAR
  x : INT;
END_VAR
  x := 1;
END_PROGRAM

CONFIGURATION config
  RESOURCE resource1 ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM program1 WITH plc_task : Main;
  END_RESOURCE
END_CONFIGURATION
"#;
        project.add_source(FileId::from_string("main.st"), content.to_owned());

        let result = project.semantic();
        assert!(result.is_empty());
    }

    #[test]
    fn memory_semantic_when_multiple_sources_then_analyzes_together() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());

        let fb_content = r#"
FUNCTION_BLOCK Counter
VAR
  count : INT;
END_VAR
  count := count + 1;
END_FUNCTION_BLOCK
"#;
        let program_content = r#"
PROGRAM Main
VAR
  c : Counter;
END_VAR
END_PROGRAM

CONFIGURATION config
  RESOURCE resource1 ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM program1 WITH plc_task : Main;
  END_RESOURCE
END_CONFIGURATION
"#;
        project.add_source(FileId::from_string("counter.st"), fb_content.to_owned());
        project.add_source(FileId::from_string("main.st"), program_content.to_owned());

        // Counter FB from counter.st should be visible to main.st
        let result = project.semantic();
        assert!(
            result.is_empty(),
            "Expected no diagnostics, got: {:?}",
            result
        );
    }

    #[test]
    fn memory_semantic_context_when_no_analysis_then_none() {
        let project = MemoryBackedProject::new(CompilerOptions::default());
        assert!(project.semantic_context().is_none());
    }

    #[test]
    fn memory_analyzed_library_when_no_analysis_then_none() {
        let project = MemoryBackedProject::new(CompilerOptions::default());
        assert!(project.analyzed_library().is_none());
    }

    #[test]
    fn memory_semantic_when_valid_program_then_analyzed_library_available() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let content = r#"
PROGRAM Main
VAR
  x : INT;
END_VAR
  x := 1;
END_PROGRAM

CONFIGURATION config
  RESOURCE resource1 ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM program1 WITH plc_task : Main;
  END_RESOURCE
END_CONFIGURATION
"#;
        project.add_source(FileId::from_string("main.st"), content.to_owned());

        let result = project.semantic();
        assert!(result.is_empty());
        assert!(project.analyzed_library().is_some());
    }

    #[test]
    fn memory_semantic_when_syntax_error_then_analyzed_library_none() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        project.add_source(
            FileId::from_string("bad.st"),
            "PROGRAM END_PROGRAM".to_owned(),
        );

        let result = project.semantic();
        assert!(!result.is_empty());
        // Foundational analysis fails when parse produces no valid library elements,
        // so analyzed_library should be None.
        assert!(project.analyzed_library().is_none());
    }

    #[test]
    fn memory_semantic_when_semantic_error_then_analyzed_library_available() {
        let mut project = MemoryBackedProject::new(CompilerOptions::default());
        let content = "TYPE\nINVALID_RANGE : INT(10..-10);\nEND_TYPE";
        project.add_source(FileId::from_string("test.st"), content.to_owned());

        let result = project.semantic();
        assert!(!result.is_empty());
        // Type resolution succeeds even with semantic diagnostics, so
        // the analyzed library should be available.
        assert!(project.analyzed_library().is_some());
    }
}

#[cfg(test)]
mod library_files_tests;

#[cfg(test)]
mod tc2_standard_tests;

#[cfg(test)]
mod tc2_system_tests;

#[cfg(test)]
mod tc2_utilities_tests;

#[cfg(test)]
mod twincat_base_set_tests;
