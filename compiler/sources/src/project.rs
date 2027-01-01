//! Project management for multiple source files

use std::{collections::HashMap, path::Path};

use ironplc_dsl::{common::Library, core::FileId, diagnostic::Diagnostic};
use ironplc_parser::options::CompilerOptions;
use log::{debug, info, trace};

use crate::file_access::FileAccess;
use crate::file_type::FileType;
use crate::libraries::{
    is_definition, CompatLibrary, LibraryName, LibraryReference, LibraryRegistry,
};
use crate::source::Source;
use crate::task_configuration::ProjectTaskFiles;

/// A project consisting of one or more source files
pub struct SourceProject {
    /// The source files in the project
    sources: HashMap<FileId, Source>,
    /// Parse options applied to all sources
    compiler_options: CompilerOptions,
    /// Names of the activated compatibility libraries, in activation order.
    ///
    /// The active set comes only from explicit activation (a project-file
    /// reference or an explicit CLI/playground request) and is never inferred
    /// from source content (`REQ-CL-sources-005`).
    activated_libraries: Vec<LibraryName>,
    /// Names of library references to ignore when discovering a project
    /// (`REQ-CL-sources-010`).
    ignored_libraries: Vec<LibraryName>,
    /// The project each source file came from, by the name the project goes
    /// by (see [`crate::discovery::NamedProject`]). A file that came from no
    /// project is not recorded.
    file_projects: HashMap<FileId, String>,
    /// The files of [`Self::file_projects`], in the order they were first
    /// recorded: for a discovered project, the order its `.plcproj` lists
    /// them.
    file_order: Vec<FileId>,
    /// The manifest each project came from, by the name the project goes by.
    project_manifests: HashMap<String, FileId>,
    /// The references each project's `.plcproj` declares, by the name the
    /// project goes by (`REQ-CL-sources-015`).
    project_references: HashMap<String, Vec<LibraryReference>>,
}

/// The libraries of a project's sources, ready to analyze together.
pub struct SourceLibraries<'a> {
    /// The library of each source that parsed, ordered by file, except the
    /// task files of a project, which are in [`Self::configurations`].
    pub libraries: Vec<&'a Library>,
    /// One configuration for each project with a task file, gathering its
    /// task files (REQ-TTF-sources-008).
    pub configurations: Vec<Library>,
    /// What parsing the sources reported.
    pub diagnostics: Vec<Diagnostic>,
    /// Whether any source failed to parse.
    pub any_failed: bool,
}

impl SourceLibraries<'_> {
    /// Every library, the sources' first and then the configurations.
    pub fn all(&self) -> impl Iterator<Item = &Library> {
        self.libraries
            .iter()
            .copied()
            .chain(self.configurations.iter())
    }
}

impl Default for SourceProject {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceProject {
    /// Create a new empty project
    pub fn new() -> Self {
        SourceProject {
            sources: HashMap::new(),
            compiler_options: CompilerOptions::default(),
            activated_libraries: Vec::new(),
            ignored_libraries: Vec::new(),
            file_projects: HashMap::new(),
            file_order: Vec::new(),
            project_manifests: HashMap::new(),
            project_references: HashMap::new(),
        }
    }

    /// Create a new project with specific parse options
    pub fn with_options(compiler_options: CompilerOptions) -> Self {
        SourceProject {
            sources: HashMap::new(),
            compiler_options,
            activated_libraries: Vec::new(),
            ignored_libraries: Vec::new(),
            file_projects: HashMap::new(),
            file_order: Vec::new(),
            project_manifests: HashMap::new(),
            project_references: HashMap::new(),
        }
    }

    /// The options every source of the project is parsed with.
    pub fn compiler_options(&self) -> &CompilerOptions {
        &self.compiler_options
    }

    /// Set the activated compatibility libraries by name (in activation order).
    ///
    /// Replaces any previously activated set. Activation is out of band — it
    /// never touches source text — and comes only from an explicit channel such
    /// as a project-file reference or a `--library` request.
    pub fn set_activated_libraries(&mut self, names: Vec<LibraryName>) {
        self.activated_libraries = names;
    }

    /// Set the names of the library references that discovering a project
    /// ignores: such a reference activates nothing and reports nothing
    /// (`REQ-CL-sources-010`). Applies to directories discovered afterwards.
    pub fn set_ignored_libraries(&mut self, names: Vec<LibraryName>) {
        self.ignored_libraries = names;
    }

    /// The names of the activated compatibility libraries, in activation order.
    pub fn activated_libraries(&self) -> &[LibraryName] {
        &self.activated_libraries
    }

    /// Records that the source file `file` came from the project named
    /// `project`. A file recorded again keeps the project it was recorded
    /// with first.
    pub fn set_file_project(&mut self, file: FileId, project: &str) {
        if let std::collections::hash_map::Entry::Vacant(entry) =
            self.file_projects.entry(file.clone())
        {
            entry.insert(project.to_string());
            self.file_order.push(file);
        }
    }

    /// Records that the project named `project` came from the manifest
    /// `manifest`, such as its `.plcproj`. What IronPLC builds for the
    /// project with no text of its own, such as the configuration of its
    /// task files, is labelled there.
    pub fn set_project_manifest(&mut self, project: &str, manifest: FileId) {
        self.project_manifests
            .entry(project.to_string())
            .or_insert(manifest);
    }

    /// The references each discovered project's `.plcproj` declares, by the
    /// name the project goes by.
    pub fn project_references(&self) -> &HashMap<String, Vec<LibraryReference>> {
        &self.project_references
    }

    /// The project each recorded source file came from.
    pub fn file_projects(&self) -> &HashMap<FileId, String> {
        &self.file_projects
    }

    /// Load the activated compatibility libraries from the bundled registry.
    ///
    /// Returns each activated library that resolves, its declarations parsed,
    /// plus one diagnostic per library that could not be loaded (unshipped name
    /// or malformed manifest). The libraries are returned in activation order,
    /// which callers inject ahead of user source; once merged they are ordinary
    /// declarations, so a user declaration of the same name in the same scope
    /// is a duplicate (`REQ-CL-analyzer-007`).
    pub fn load_activated_libraries(&self) -> (Vec<CompatLibrary>, Vec<Diagnostic>) {
        let registry = LibraryRegistry::bundled();
        let mut libraries = Vec::new();
        let mut diagnostics = Vec::new();
        // A library definition has no sources to load: the analyzer declares
        // its entries (see `activated_definitions`).
        for name in self
            .activated_libraries
            .iter()
            .filter(|name| !is_definition(name))
        {
            match registry.load(name) {
                Ok(loaded) => libraries.push(loaded),
                Err(diagnostic) => diagnostics.push(diagnostic),
            }
        }
        (libraries, diagnostics)
    }

    /// The activated libraries that are library definitions, which the
    /// analyzer declares rather than loading sources for.
    pub fn activated_definitions(&self) -> impl Iterator<Item = &LibraryName> {
        self.activated_libraries
            .iter()
            .filter(|name| is_definition(name))
    }

    /// Add a source file to the project by file ID
    pub fn add_file(&mut self, file_id: FileId) -> Result<(), Diagnostic> {
        self.add_file_within(file_id, &FileAccess::unrestricted())
    }

    /// Add a source file that `access` allows to the project by file ID
    pub fn add_file_within(
        &mut self,
        file_id: FileId,
        access: &FileAccess,
    ) -> Result<(), Diagnostic> {
        match Source::try_from_file_id_within(&file_id, self.compiler_options, access) {
            Ok(src) => {
                self.add_source(file_id, src.as_string().to_string());
                Ok(())
            }
            Err(err) => Err(err),
        }
    }

    /// Add source content directly to the project
    pub fn add_source(&mut self, file_id: FileId, content: String) {
        trace!("Adding source file: {}", file_id);
        let source = Source::new(content, &file_id, self.compiler_options);
        self.sources.insert(file_id, source);
    }

    /// Add source content whose file type is supplied rather than derived from
    /// the file ID's extension.
    ///
    /// Used for content that never had a filename (the playground editor's
    /// buffer), where the caller detects the type from the content itself.
    pub fn add_source_with_file_type(
        &mut self,
        file_id: FileId,
        content: String,
        file_type: FileType,
    ) {
        trace!("Adding source file: {} as {:?}", file_id, file_type);
        let source = Source::with_file_type(content, &file_id, self.compiler_options, file_type);
        self.sources.insert(file_id, source);
    }

    /// Get a source by file ID
    pub fn get_source(&self, file_id: &FileId) -> Option<&Source> {
        self.sources.get(file_id)
    }

    /// Get a mutable source by file ID
    pub fn get_source_mut(&mut self, file_id: &FileId) -> Option<&mut Source> {
        self.sources.get_mut(file_id)
    }

    /// Get all sources
    pub fn sources(&self) -> Vec<&Source> {
        self.sources.values().collect()
    }

    /// Get all sources mutably
    pub fn sources_mut(&mut self) -> Vec<&mut Source> {
        self.sources.values_mut().collect()
    }

    /// Initialize project from a directory using project discovery.
    ///
    /// Detects existing project structures (Beremiz, TwinCAT) and loads
    /// the appropriate set of files. Falls back to enumerating all
    /// supported files when no specific project is detected.
    pub fn initialize_from_directory(&mut self, dir: &Path) -> Vec<Diagnostic> {
        self.sources.clear();
        self.activated_libraries.clear();
        self.file_projects.clear();
        self.file_order.clear();
        self.project_manifests.clear();
        self.project_references.clear();
        self.discover_and_add(dir)
    }

    /// Initialize project from multiple directories using project
    /// discovery, merging all discovered files into one compilation unit.
    ///
    /// Unlike calling `initialize_from_directory` once per directory,
    /// this does not clear sources between directories -- each directory
    /// is discovered independently and its files are merged into the same
    /// project. A directory that fails discovery contributes one
    /// diagnostic but does not prevent the other directories from
    /// loading.
    pub fn initialize_from_directories(&mut self, dirs: &[&Path]) -> Vec<Diagnostic> {
        self.sources.clear();
        self.activated_libraries.clear();
        self.file_projects.clear();
        self.file_order.clear();
        self.project_manifests.clear();
        self.project_references.clear();
        let mut errors = vec![];
        for dir in dirs {
            errors.extend(self.discover_and_add(dir));
        }
        errors
    }

    /// Discovers the project rooted at `dir` and adds every discovered
    /// file to `self.sources`. Does not clear existing sources first --
    /// callers control whether/when to clear.
    fn discover_and_add(&mut self, dir: &Path) -> Vec<Diagnostic> {
        info!("Initializing project from directory: {}", dir.display());

        let discovered = match crate::discovery::discover(dir) {
            Ok(project) => project,
            Err(diag) => return vec![diag],
        };

        info!(
            "Discovered {:?} project with {} files",
            discovered.project_type,
            discovered.files.len()
        );

        // A file the manifest names but discovery could not find is a problem
        // of the project, even though the files it did find are loaded.
        let mut errors = discovered.errors;

        // Auto-activate the compatibility libraries the project declares it
        // references (`REQ-CL-sources-001`). Resolution is by strict name match
        // against the bundled registry; a referenced-but-unshipped library
        // contributes a diagnostic naming it (`REQ-CL-sources-004`) but does not
        // abort discovery. Activation is out of band -- the source text is never
        // touched. A reference the caller named to ignore activates nothing and
        // reports nothing (`REQ-CL-sources-010`).
        let (activated, reference_diagnostics) = LibraryRegistry::bundled()
            .resolve_references_with(&discovered.library_references, &[], &self.ignored_libraries);
        for name in activated {
            if !self.activated_libraries.contains(&name) {
                debug!("Auto-activating referenced library: {name}");
                self.activated_libraries.push(name);
            }
        }
        errors.extend(reference_diagnostics);

        for file_path in &discovered.files {
            let file_id = FileId::from_path(file_path);
            if let Err(err) = self.add_file(file_id) {
                errors.push(err);
            }
        }
        for project in &discovered.projects {
            for file_path in &project.files {
                self.set_file_project(FileId::from_path(file_path), &project.name);
            }
            self.set_project_manifest(&project.name, FileId::from_path(&project.manifest));
            self.project_references
                .entry(project.name.clone())
                .or_insert_with(|| project.references.clone());
        }
        errors
    }

    /// Remove a source file from the project
    pub fn remove_source(&mut self, file_id: &FileId) -> Option<Source> {
        if self.file_projects.remove(file_id).is_some() {
            self.file_order.retain(|file| file != file_id);
        }
        self.sources.remove(file_id)
    }

    /// Clear all sources from the project
    pub fn clear(&mut self) {
        self.sources.clear();
        self.file_projects.clear();
        self.file_order.clear();
        self.project_manifests.clear();
        self.project_references.clear();
    }

    /// Parses every source and returns the libraries to analyze together.
    ///
    /// The sources are ordered by file, so the merged order, and everything
    /// analysis decides from it, is the same from run to run. The task files
    /// of each project are gathered into one configuration
    /// (REQ-TTF-sources-008).
    pub fn libraries(&mut self) -> SourceLibraries<'_> {
        let positions: HashMap<&FileId, usize> = self
            .file_order
            .iter()
            .enumerate()
            .map(|(position, file)| (file, position))
            .collect();
        let mut project_positions: HashMap<&str, usize> = HashMap::new();
        for file in &self.file_order {
            let next = project_positions.len();
            project_positions
                .entry(self.file_projects[file].as_str())
                .or_insert(next);
        }

        let mut sources: Vec<&mut Source> = self.sources.values_mut().collect();
        sources.sort_by_key(|source| source.file_id().to_string());

        let mut libraries = Vec::new();
        let mut diagnostics = Vec::new();
        let mut any_failed = false;
        let mut task_files = ProjectTaskFiles::default();
        for source in sources {
            let file_id = source.file_id().clone();
            let project = self
                .file_projects
                .get(&file_id)
                .map(|name| (name.as_str(), positions[&file_id]));
            match source.library() {
                Ok(library) => libraries.extend(task_files.take(&file_id, project, library)),
                Err(errors) => {
                    any_failed = true;
                    diagnostics.extend(errors);
                }
            }
        }

        SourceLibraries {
            libraries,
            configurations: task_files.configurations(&project_positions, &self.project_manifests),
            diagnostics,
            any_failed,
        }
    }

    /// Get the number of sources in the project
    pub fn len(&self) -> usize {
        self.sources.len()
    }

    /// Check if the project is empty
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_dsl::core::FileId;

    #[test]
    fn new_project_is_empty() {
        let project = SourceProject::new();
        assert!(project.is_empty());
        assert_eq!(project.len(), 0);
    }

    #[test]
    fn add_source_increases_count() {
        let mut project = SourceProject::new();
        let file_id = FileId::from_string("test.st");
        project.add_source(file_id.clone(), "PROGRAM Main END_PROGRAM".to_string());

        assert_eq!(project.len(), 1);
        assert!(!project.is_empty());
        assert!(project.get_source(&file_id).is_some());
    }

    /// The playground's case: a buffer with no filename, so the extension
    /// cannot say what it is. Detection is the caller's, and the supplied type
    /// -- not the file ID -- decides which parser runs.
    #[test]
    fn add_source_with_file_type_when_xml_content_and_no_extension_then_parses_as_xml() {
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<project xmlns="http://www.plcopen.org/xml/tc6_0201">
  <types>
    <dataTypes/>
    <pous>
      <pou name="main" pouType="program">
        <interface>
          <localVars>
            <variable name="x"><type><INT/></type></variable>
          </localVars>
        </interface>
        <body>
          <ST>
            <xhtml xmlns="http://www.w3.org/1999/xhtml">x := 1;</xhtml>
          </ST>
        </body>
      </pou>
    </pous>
  </types>
</project>"#;
        let file_id = FileId::default();

        let mut project = SourceProject::new();
        project.add_source_with_file_type(
            file_id.clone(),
            content.to_string(),
            FileType::from_content(content),
        );

        let source = project.get_source_mut(&file_id).unwrap();
        assert_eq!(source.file_type(), FileType::Xml);
        assert!(
            source.library().is_ok(),
            "the XML parser should have run despite the file ID having no extension"
        );
    }

    #[test]
    fn remove_source_decreases_count() {
        let mut project = SourceProject::new();
        let file_id = FileId::from_string("test.st");
        project.add_source(file_id.clone(), "PROGRAM Main END_PROGRAM".to_string());

        let removed = project.remove_source(&file_id);
        assert!(removed.is_some());
        assert_eq!(project.len(), 0);
        assert!(project.is_empty());
    }

    #[test]
    fn clear_removes_all_sources() {
        let mut project = SourceProject::new();
        project.add_source(FileId::from_string("test1.st"), "content1".to_string());
        project.add_source(FileId::from_string("test2.xml"), "content2".to_string());

        assert_eq!(project.len(), 2);
        project.clear();
        assert_eq!(project.len(), 0);
        assert!(project.is_empty());
    }

    #[test]
    fn sources_returns_all_sources() {
        let mut project = SourceProject::new();
        project.add_source(FileId::from_string("test1.st"), "content1".to_string());
        project.add_source(FileId::from_string("test2.xml"), "content2".to_string());

        let sources = project.sources();
        assert_eq!(sources.len(), 2);
    }

    #[test]
    fn default_creates_empty_project() {
        let project = SourceProject::default();
        assert!(project.is_empty());
        assert_eq!(project.len(), 0);
    }

    #[test]
    fn add_file_error_handling() {
        let mut project = SourceProject::new();
        // Try to add a file that doesn't exist
        let result = project.add_file(FileId::from_string("/nonexistent/file.st"));
        assert!(result.is_err());
    }

    #[test]
    fn get_source_mut_returns_mutable_reference() {
        let mut project = SourceProject::new();
        let file_id = FileId::from_string("test.st");
        project.add_source(file_id.clone(), "content".to_string());

        let source_mut = project.get_source_mut(&file_id);
        assert!(source_mut.is_some());

        let nonexistent = project.get_source_mut(&FileId::from_string("nonexistent.st"));
        assert!(nonexistent.is_none());
    }

    #[test]
    fn sources_mut_returns_mutable_references() {
        let mut project = SourceProject::new();
        project.add_source(FileId::from_string("test1.st"), "content1".to_string());
        project.add_source(FileId::from_string("test2.xml"), "content2".to_string());

        let sources_mut = project.sources_mut();
        assert_eq!(sources_mut.len(), 2);
    }

    #[test]
    fn get_source_when_added_by_file_id_then_returns_the_item() {
        let mut project = SourceProject::new();
        let file_id = FileId::from_string("test.st");
        project.add_source(file_id.clone(), "content".to_string());

        // Get the source and verify FileId equality
        let source = project.get_source(&file_id).unwrap();

        // Both the HashMap key and the Source's internal file_id should be equal
        assert_eq!(file_id, *source.file_id());
    }

    #[test]
    fn initialize_from_nonexistent_directory() {
        let mut project = SourceProject::new();
        let diagnostics = project.initialize_from_directory(Path::new("/nonexistent/directory"));

        assert!(!diagnostics.is_empty());
        assert!(project.is_empty());
    }

    #[test]
    fn with_options_creates_project_with_compiler_options() {
        use ironplc_parser::options::CompilerOptions;
        let options = CompilerOptions::default();
        let project = SourceProject::with_options(options);
        assert!(project.is_empty());
        assert_eq!(project.len(), 0);
    }

    #[test]
    fn initialize_from_directory_with_st_files_loads_them() {
        use std::fs;
        use tempfile::TempDir;

        let dir = TempDir::new().unwrap();
        let st_path = dir.path().join("main.st");
        fs::write(&st_path, "PROGRAM Main\nEND_PROGRAM").unwrap();

        let mut project = SourceProject::new();
        let errors = project.initialize_from_directory(dir.path());

        assert!(errors.is_empty(), "Expected no errors, got: {:?}", errors);
        assert_eq!(project.len(), 1);
    }

    #[spec_test_macro::spec_test(REQ_BSD_sources_003)]
    fn activated_libraries_when_twincat_and_no_project_file_then_only_named_definitions() {
        use ironplc_parser::options::{CompilerOptions, Profile};

        let mut project =
            SourceProject::with_options(CompilerOptions::from_profile(Profile::TwinCat));
        project.add_source(
            FileId::from_string("main.st"),
            "PROGRAM main END_PROGRAM".to_string(),
        );
        assert!(project.activated_libraries().is_empty());

        project.set_activated_libraries(vec![LibraryName::from("Tc2_Standard")]);
        assert_eq!(
            project.activated_libraries(),
            [LibraryName::from("Tc2_Standard")]
        );
    }

    #[spec_test_macro::spec_test(REQ_BSD_sources_005)]
    fn initialize_from_directory_when_plcproj_has_no_references_then_activates_nothing() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources/test/discovery/plcproj_only");

        let mut project = SourceProject::new();
        let errors = project.initialize_from_directory(&dir);

        assert!(errors.is_empty(), "unexpected: {errors:?}");
        assert!(project.activated_libraries().is_empty());
    }

    #[spec_test_macro::spec_test(REQ_BSD_sources_001)]
    fn initialize_from_directory_when_plcproj_then_base_set_unchanged() {
        use ironplc_parser::options::{BaseSetName, CompilerOptions};
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources/test/discovery/plcproj_only");
        let options = CompilerOptions {
            base_set: BaseSetName::Codesys,
            ..CompilerOptions::default()
        };

        let mut project = SourceProject::with_options(options);
        project.initialize_from_directory(&dir);

        assert_eq!(project.len(), 1);
        assert_eq!(project.compiler_options().base_set, BaseSetName::Codesys);
    }

    #[test]
    fn initialize_from_directory_when_twincat_solution_then_records_project_of_each_file() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources/test/discovery/two_plcproj_directories");

        let mut project = SourceProject::new();
        project.initialize_from_directory(&dir);

        let mut projects: Vec<(String, String)> = project
            .file_projects()
            .iter()
            .map(|(file, name)| {
                let path = file.to_string();
                let file_name = Path::new(&path).file_name().unwrap().to_string_lossy();
                (file_name.into_owned(), name.clone())
            })
            .collect();
        projects.sort();
        assert_eq!(
            projects,
            [
                ("FB_Shared.TcPOU".to_string(), "SharedLib".to_string()),
                ("MAIN.TcPOU".to_string(), "Main".to_string()),
            ]
        );
    }

    #[test]
    fn initialize_from_directory_when_listed_file_missing_then_reports_it_and_loads_rest() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources/test/discovery/plcproj_valid_and_missing_entries");

        let mut project = SourceProject::new();
        let errors = project.initialize_from_directory(&dir);

        assert_eq!(errors.len(), 1, "unexpected: {errors:?}");
        assert_eq!(
            errors[0].code,
            ironplc_problems::Problem::CannotReadFile.code()
        );
        assert_eq!(project.len(), 1);
    }

    #[test]
    fn set_file_project_when_file_recorded_twice_then_first_project_kept() {
        let mut project = SourceProject::new();
        project.set_file_project(FileId::from_string("shared.st"), "ProjectA");
        project.set_file_project(FileId::from_string("shared.st"), "ProjectB");

        assert_eq!(
            project
                .file_projects()
                .get(&FileId::from_string("shared.st")),
            Some(&"ProjectA".to_string())
        );
    }

    #[test]
    fn initialize_from_directory_clears_existing_sources() {
        use std::fs;
        use tempfile::TempDir;

        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("main.st"), "PROGRAM Main\nEND_PROGRAM").unwrap();

        let mut project = SourceProject::new();
        // Pre-populate
        project.add_source(FileId::from_string("old.st"), "old content".to_string());
        assert_eq!(project.len(), 1);

        let errors = project.initialize_from_directory(dir.path());
        assert!(errors.is_empty());
        // Old source should be gone, replaced by the discovered file
        assert_eq!(project.len(), 1);
        assert!(project.get_source(&FileId::from_string("old.st")).is_none());
    }

    #[test]
    fn initialize_from_directory_with_empty_directory_returns_empty_project() {
        use tempfile::TempDir;

        let dir = TempDir::new().unwrap();
        let mut project = SourceProject::new();
        let errors = project.initialize_from_directory(dir.path());

        assert!(errors.is_empty());
        assert!(project.is_empty());
    }

    // -----------------------------------------------------------------
    // Multi-directory initialization.
    // -----------------------------------------------------------------

    #[test]
    fn initialize_from_directories_when_two_directories_then_merges_both() {
        use std::fs;
        use tempfile::TempDir;

        let dir1 = TempDir::new().unwrap();
        fs::write(dir1.path().join("a.st"), "PROGRAM A\nEND_PROGRAM").unwrap();

        let dir2 = TempDir::new().unwrap();
        fs::write(dir2.path().join("b.st"), "PROGRAM B\nEND_PROGRAM").unwrap();

        let mut project = SourceProject::new();
        let errors = project.initialize_from_directories(&[dir1.path(), dir2.path()]);

        assert!(errors.is_empty(), "Expected no errors, got: {:?}", errors);
        assert_eq!(project.len(), 2);
    }

    #[test]
    fn initialize_from_directories_clears_existing_sources_once_not_per_directory() {
        use std::fs;
        use tempfile::TempDir;

        let dir1 = TempDir::new().unwrap();
        fs::write(dir1.path().join("a.st"), "PROGRAM A\nEND_PROGRAM").unwrap();

        let dir2 = TempDir::new().unwrap();
        fs::write(dir2.path().join("b.st"), "PROGRAM B\nEND_PROGRAM").unwrap();

        let mut project = SourceProject::new();
        project.add_source(FileId::from_string("old.st"), "old content".to_string());

        let errors = project.initialize_from_directories(&[dir1.path(), dir2.path()]);

        assert!(errors.is_empty());
        // Old, pre-existing source is gone, but both new directories'
        // files are present -- proving the second directory's discovery
        // didn't wipe out the first directory's files.
        assert!(project.get_source(&FileId::from_string("old.st")).is_none());
        assert_eq!(project.len(), 2);
    }

    #[test]
    fn initialize_from_directories_when_one_directory_fails_then_other_still_loads() {
        use std::fs;
        use tempfile::TempDir;

        let dir1 = TempDir::new().unwrap();
        fs::write(dir1.path().join("a.st"), "PROGRAM A\nEND_PROGRAM").unwrap();

        let nonexistent = std::path::PathBuf::from("/nonexistent/does/not/exist");

        let mut project = SourceProject::new();
        let errors = project.initialize_from_directories(&[dir1.path(), &nonexistent]);

        assert_eq!(errors.len(), 1);
        assert_eq!(project.len(), 1);
    }

    #[test]
    fn add_file_when_file_exists_then_succeeds() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        let mut tmp = NamedTempFile::with_suffix(".st").unwrap();
        write!(tmp, "PROGRAM Main\nEND_PROGRAM").unwrap();
        let path = tmp.path().to_str().unwrap().to_string();

        let mut project = SourceProject::new();
        let result = project.add_file(FileId::from_string(&path));
        assert!(result.is_ok());
        assert_eq!(project.len(), 1);
    }

    #[test]
    fn mixed_xml_and_st_sources_parse_successfully() {
        let mut project = SourceProject::new();

        // Add ST source defining a type
        let st_content = r#"
TYPE
  Counter : INT := 0;
END_TYPE

FUNCTION_BLOCK FB_Counter
VAR
  count : Counter;
END_VAR
END_FUNCTION_BLOCK
"#;
        project.add_source(FileId::from_string("types.st"), st_content.to_string());

        // Add XML source defining a program
        let xml_content = r#"<?xml version="1.0" encoding="UTF-8"?>
<project xmlns="http://www.plcopen.org/xml/tc6_0201">
  <fileHeader companyName="Test" productName="Test" productVersion="1.0" creationDateTime="2024-01-01T00:00:00"/>
  <contentHeader name="TestProject">
    <coordinateInfo>
      <fbd><scaling x="1" y="1"/></fbd>
      <ld><scaling x="1" y="1"/></ld>
      <sfc><scaling x="1" y="1"/></sfc>
    </coordinateInfo>
  </contentHeader>
  <types>
    <dataTypes/>
    <pous>
      <pou name="MainProgram" pouType="program">
        <interface>
          <localVars>
            <variable name="x"><type><INT/></type></variable>
          </localVars>
        </interface>
        <body>
          <ST>
            <xhtml xmlns="http://www.w3.org/1999/xhtml">x := x + 1;</xhtml>
          </ST>
        </body>
      </pou>
    </pous>
  </types>
</project>"#;
        project.add_source(FileId::from_string("main.xml"), xml_content.to_string());

        // Both sources should parse successfully
        assert_eq!(project.len(), 2);

        // Parse the ST source
        let st_source = project
            .get_source_mut(&FileId::from_string("types.st"))
            .unwrap();
        let st_library = st_source.library();
        assert!(
            st_library.is_ok(),
            "ST source should parse successfully: {:?}",
            st_library.err()
        );
        let st_lib = st_library.unwrap();
        assert_eq!(st_lib.elements.len(), 2); // 1 type + 1 function block

        // Parse the XML source
        let xml_source = project
            .get_source_mut(&FileId::from_string("main.xml"))
            .unwrap();
        let xml_library = xml_source.library();
        assert!(xml_library.is_ok(), "XML source should parse successfully");
        let xml_lib = xml_library.unwrap();
        assert_eq!(xml_lib.elements.len(), 1); // 1 program
    }
}
