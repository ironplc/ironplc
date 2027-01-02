//! Loading a project from disk for the editor, and what the editor is told
//! about the files a loaded project does not have
//! (`specs/design/twincat-project-discovery.md`).

use std::path::{Path, PathBuf};

use ironplc_dsl::core::FileId;
use ironplc_sources::discovery::is_twincat_manifest;
use ironplc_sources::{FileType, Support};
use log::{debug, error};
use lsp_types::{Uri, WorkspaceFolder};

use super::LspProject;
use crate::lsp_uri::to_path_buf;

/// Whether the language server checks a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileStatus {
    /// The file is part of the project, or is read without one.
    Checked,
    /// The file is read only through a project, and the loaded project does
    /// not list it.
    OutsideProject,
    /// The file is read only through a project, and none is loaded.
    NoProject,
}

impl FileStatus {
    /// The name of the status in the `ironplc/fileStatus` answer.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            FileStatus::Checked => "checked",
            FileStatus::OutsideProject => "outsideProject",
            FileStatus::NoProject => "noProject",
        }
    }
}

/// Whether the file at `path` is read only when a project manifest lists it.
fn is_read_through_manifest(path: &Path) -> bool {
    matches!(
        FileType::from_path(path).support(),
        Support::ThroughManifest(_)
    )
}

impl LspProject {
    /// Initializes the project from every given workspace folder, merged
    /// into one compilation unit -- see `Project::initialize_many`.
    pub(crate) fn initialize_many(&mut self, folders: &[WorkspaceFolder]) {
        let paths: Vec<PathBuf> = folders
            .iter()
            .filter_map(|folder| match to_path_buf(&folder.uri) {
                Ok(path) => Some(path),
                Err(_) => {
                    error!(
                        "URL must be convertible to a file path {}",
                        folder.uri.as_str()
                    );
                    None
                }
            })
            .collect();
        let refs: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();
        self.load(&refs);
    }

    /// Replaces the project with the one `paths` name, keeping the problems
    /// found on the way for `semantic_all` to report (`REQ-TPD-cli-003`).
    ///
    /// The paths decide the profile, so the options are selected again
    /// (`REQ-TPD-cli-006`).
    fn load(&mut self, paths: &[&Path]) {
        self.loaded_paths = paths.iter().map(|path| path.to_path_buf()).collect();
        if let Some(factory) = &self.factory {
            let new = factory(paths);
            self.wrapped = new.project;
            self.compiler_options = new.compiler_options;
            self.selected_profile = new.selected_profile;
            self.configuration_file = new.configuration_file;
            self.load_diagnostics = new.diagnostics;
        } else {
            self.load_diagnostics.clear();
        }
        self.load_diagnostics
            .extend(self.wrapped.initialize_many(paths));
    }

    /// Records that the editor opened the document at `uri`.
    ///
    /// A project manifest is not source text. Opening one loads the project
    /// it names when no source file is loaded, and otherwise does nothing
    /// (`REQ-TPD-cli-005`).
    pub(crate) fn open_text_document(&mut self, uri: &Uri, content: String) {
        match to_path_buf(uri) {
            Ok(path) if is_twincat_manifest(&path) => {
                if self.wrapped.sources().is_empty() {
                    debug!("Loading the project the opened manifest names");
                    self.load(&[&path]);
                }
            }
            _ => self.change_text_document(uri, content),
        }
    }

    /// Whether the editor's text for the file at `path` is read. A project
    /// manifest is read from disk only, and a file read only through a
    /// manifest, such as a TwinCAT file, is read only when the loaded project
    /// lists it (ADR-0071, `REQ-TPD-cli-001`).
    pub(super) fn is_read(&self, path: &Path) -> bool {
        !is_twincat_manifest(path)
            && (!is_read_through_manifest(path)
                || self.wrapped.find(&FileId::from_path(path)).is_some())
    }

    /// The paths to compile to run the code of the file at `uri`
    /// (`REQ-TPD-cli-009`).
    ///
    /// A file read only through a manifest is compiled with its project,
    /// which is what the loaded paths name. When the loaded project does not
    /// list it, there is nothing to compile. Any other file is compiled on
    /// its own.
    pub(crate) fn compile_paths(&self, uri: &Uri) -> Vec<PathBuf> {
        let Ok(path) = to_path_buf(uri) else {
            return Vec::new();
        };
        if !is_read_through_manifest(&path) {
            vec![path]
        } else if self.is_read(&path) {
            self.loaded_paths.clone()
        } else {
            Vec::new()
        }
    }

    /// Whether the file at `uri` is checked, and if not, why
    /// (`REQ-TPD-cli-002`).
    pub(crate) fn file_status(&self, uri: &Uri) -> FileStatus {
        let Ok(path) = to_path_buf(uri) else {
            return FileStatus::Checked;
        };
        if !is_read_through_manifest(&path) || self.is_read(&path) {
            return FileStatus::Checked;
        }
        let project_loaded = self
            .wrapped
            .sources()
            .iter()
            .any(|source| matches!(source.file_type().support(), Support::ThroughManifest(_)));
        if project_loaded {
            FileStatus::OutsideProject
        } else {
            FileStatus::NoProject
        }
    }
}
