//! The project a tool call works on.
//!
//! Every tool that analyzes source opens its project here, so each accepts
//! the same inputs and none decides for itself how files or libraries are
//! loaded. A call describes a project in one of two ways (REQ-STL-mcp-007):
//! the text of its files in `sources`, or `paths` the server reads, which it
//! loads exactly as `ironplcc` loads the paths on its command line.

use std::path::{Path, PathBuf};

use ironplc_analyzer::SemanticContext;
use ironplc_dsl::common::Library;
use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_parser::options::CompilerOptions;
use ironplc_project::{CompileOutput, FileBackedProject, MemoryBackedProject, Project};
use ironplc_sources::configuration::Configuration;
use ironplc_sources::{FileAccess, LibraryName, Source};
use schemars::JsonSchema;
use serde::Deserialize;

use super::common::{
    parse_options, parse_options_for_paths, validate_sources, validation_diagnostic, SourceInput,
};

/// The input fields that say which files and libraries a tool works on.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct FilesInput {
    /// The source files, as text. Give either `sources` or `paths`.
    #[serde(default)]
    pub sources: Option<Vec<SourceInput>>,
    /// Absolute paths of the projects to read from disk, each a project file
    /// (`.sln`, `.plcproj`, `plc.xml`), the folder that holds one, or a
    /// source file. Several are analyzed together. Prefer this to `sources`
    /// for a project that is on disk: it activates the libraries the project
    /// references. Each must be in a folder the user allowed.
    #[serde(default)]
    pub paths: Option<Vec<String>>,
    /// Names of bundled vendor libraries to activate (e.g. `"Tc2_System"`),
    /// besides those a project in `paths` references.
    #[serde(default)]
    pub libraries: Vec<String>,
    /// Names of libraries that a project in `paths` references and that are
    /// to be ignored.
    #[serde(default)]
    pub ignored_libraries: Vec<String>,
}

impl FilesInput {
    /// What the input describes, with `access` to the files on disk; `None`
    /// when the user allowed no folder.
    pub fn with_access<'a>(&'a self, access: Option<&'a FileAccess>) -> ProjectFiles<'a> {
        ProjectFiles {
            sources: self.sources.as_deref(),
            paths: self.paths.as_deref(),
            libraries: &self.libraries,
            ignored_libraries: &self.ignored_libraries,
            access,
        }
    }
}

/// The files and libraries a tool works on, and what it may read from disk.
#[derive(Clone, Copy, Debug)]
pub struct ProjectFiles<'a> {
    sources: Option<&'a [SourceInput]>,
    paths: Option<&'a [String]>,
    libraries: &'a [String],
    ignored_libraries: &'a [String],
    access: Option<&'a FileAccess>,
}

/// Source files alone, with no library and nothing read from disk.
impl<'a> From<&'a [SourceInput]> for ProjectFiles<'a> {
    fn from(sources: &'a [SourceInput]) -> Self {
        ProjectFiles {
            sources: Some(sources),
            paths: None,
            libraries: &[],
            ignored_libraries: &[],
            access: None,
        }
    }
}

impl<'a> From<&'a Vec<SourceInput>> for ProjectFiles<'a> {
    fn from(sources: &'a Vec<SourceInput>) -> Self {
        sources.as_slice().into()
    }
}

impl<'a, const N: usize> From<&'a [SourceInput; N]> for ProjectFiles<'a> {
    fn from(sources: &'a [SourceInput; N]) -> Self {
        sources.as_slice().into()
    }
}

/// The project of one tool call (REQ-ARC-mcp-010).
pub struct OpenProject {
    project: Box<dyn Project>,
    /// The files the project holds: in the order supplied, or sorted when
    /// they were read from disk.
    files: Vec<FileId>,
    compiler_options: CompilerOptions,
    /// What loading the project reported, which analysis cannot find again.
    load_diagnostics: Vec<Diagnostic>,
}

/// Opens the project a tool call describes.
///
/// Invalid inputs are returned as diagnostics, and then the tool does not run.
pub fn open_project<'a>(
    files: impl Into<ProjectFiles<'a>>,
    options: &serde_json::Value,
) -> Result<OpenProject, Vec<Diagnostic>> {
    let files = files.into();
    match (files.sources, files.paths) {
        (Some(sources), None) => {
            let errors = validate_sources(sources);
            if !errors.is_empty() {
                return Err(errors);
            }
            Ok(OpenProject::from_sources(
                sources,
                library_names(files.libraries),
                parse_options(options)?,
            ))
        }
        (None, Some(paths)) => {
            let (paths, access) = validate_paths(paths, files.access)?;
            let configuration =
                Configuration::for_paths_within(&paths, access).map_err(|problem| vec![problem])?;
            let options = parse_options_for_paths(options, &configuration, &paths, access)?;
            let (project, load_diagnostics) = FileBackedProject::load(
                &paths,
                options,
                &library_names(files.libraries),
                &configuration.ignored_libraries(library_names(files.ignored_libraries)),
                access,
            );
            Ok(OpenProject::from_disk(project, options, load_diagnostics))
        }
        _ => Err(vec![validation_diagnostic(
            "Give either `sources` or `paths`, and not both.",
        )]),
    }
}

impl OpenProject {
    /// A project in memory holding `sources`, each recorded with the project
    /// it belongs to (REQ-ARC-mcp-011, REQ-ARC-mcp-013), with `libraries`
    /// active (REQ-ARC-mcp-015).
    fn from_sources(
        sources: &[SourceInput],
        libraries: Vec<LibraryName>,
        options: CompilerOptions,
    ) -> Self {
        let mut project = MemoryBackedProject::new(options);
        project.set_activated_libraries(libraries);
        let mut files = Vec::new();
        for src in sources {
            let file_id = FileId::from_string(&src.name);
            project.add_source(file_id.clone(), src.content.clone());
            if let Some(name) = &src.project {
                project.set_file_project(file_id.clone(), name);
            }
            files.push(file_id);
        }
        OpenProject {
            project: Box::new(project),
            files,
            compiler_options: options,
            load_diagnostics: vec![],
        }
    }

    fn from_disk(
        project: FileBackedProject,
        compiler_options: CompilerOptions,
        load_diagnostics: Vec<Diagnostic>,
    ) -> Self {
        let mut files: Vec<FileId> = project
            .sources()
            .iter()
            .map(|source| source.file_id().clone())
            .collect();
        files.sort_by_key(FileId::to_string);
        OpenProject {
            project: Box::new(project),
            files,
            compiler_options,
            load_diagnostics,
        }
    }

    /// Runs semantic analysis, and returns every problem that loading and
    /// analysis reported.
    pub fn semantic(&mut self) -> Vec<Diagnostic> {
        let mut diagnostics = self.load_diagnostics.clone();
        diagnostics.extend(self.project.semantic());
        diagnostics
    }

    /// Runs the whole compile pipeline. A problem loading the project blocks
    /// code generation, as it does for `ironplcc`.
    pub fn compile(&mut self) -> CompileOutput {
        ironplc_project::compile(
            self.project.as_mut(),
            &ironplc_codegen::EmptyLookup,
            self.load_diagnostics.clone(),
        )
    }

    /// The semantic context of the last analysis; see
    /// [`Project::semantic_context`].
    pub fn semantic_context(&self) -> Option<&SemanticContext> {
        self.project.semantic_context()
    }

    /// The library the last analysis made; see [`Project::analyzed_library`].
    pub fn analyzed_library(&self) -> Option<&Library> {
        self.project.analyzed_library()
    }

    /// The options every file is parsed with.
    pub fn compiler_options(&self) -> &CompilerOptions {
        &self.compiler_options
    }

    /// What loading the project reported.
    pub fn load_diagnostics(&self) -> &[Diagnostic] {
        &self.load_diagnostics
    }

    /// The names of the files the project holds.
    pub fn file_names(&self) -> Vec<String> {
        self.files.iter().map(FileId::to_string).collect()
    }

    /// The files the project holds.
    pub fn sources(&self) -> impl Iterator<Item = &Source> {
        self.files.iter().filter_map(|file| self.project.find(file))
    }

    /// Whether a declaration in `file` comes from an activated library rather
    /// than from the project (REQ-ARC-mcp-016).
    pub fn is_library_file(&self, file: &FileId) -> bool {
        !file.is_builtin() && !file.is_synthesized() && self.project.find(file).is_none()
    }
}

fn library_names(names: &[String]) -> Vec<LibraryName> {
    names.iter().cloned().map(LibraryName::from).collect()
}

/// The paths to read, and the access to read them with (REQ-STL-mcp-006).
fn validate_paths<'a>(
    paths: &[String],
    access: Option<&'a FileAccess>,
) -> Result<(Vec<PathBuf>, &'a FileAccess), Vec<Diagnostic>> {
    let Some(access) = access else {
        return Err(vec![validation_diagnostic(
            "This server may not read files. Send the text in `sources`, or ask the user to \
             start ironplcmcp with `--allow-dir` naming the project's folder.",
        )]);
    };
    if paths.is_empty() {
        return Err(vec![validation_diagnostic(
            "`paths` must name at least one path.",
        )]);
    }
    let errors: Vec<Diagnostic> = paths
        .iter()
        .filter(|path| !Path::new(path).is_absolute())
        .map(|path| validation_diagnostic(&format!("Path '{path}' must be absolute.")))
        .collect();
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok((paths.iter().map(PathBuf::from).collect(), access))
}
