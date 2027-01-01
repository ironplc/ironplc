//! Loads the project that paths named together make up.
//!
//! What the paths are taken to mean, and which libraries the projects they
//! hold activate, is decided here once, so every caller that names paths the
//! way a command line does gets the same project.

use std::fs::{canonicalize, metadata};
use std::path::{Path, PathBuf};

use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use log::trace;

use crate::discovery::{discover_within, DiscoveredProject, NamedProject};
use crate::file_access::FileAccess;
use crate::libraries::{LibraryName, LibraryReference, LibraryRegistry};
use crate::project::SourceProject;

/// Loads the project `paths` name, running discovery and loading every
/// resolvable file.
///
/// Returns the project together with every diagnostic discovery produced
/// (an unresolvable `.plcproj` entry, a referenced-but-unbundled
/// compatibility library, or an unreadable source file). Nothing is
/// printed here and nothing aborts: the project contains every file that
/// DID resolve, so callers run their normal work (analysis, codegen, ...)
/// against it — real diagnostics in the resolvable files must not be
/// hidden behind a discovery-time problem — and fold the returned
/// diagnostics into their final result.
///
/// Reads only what `access` allows, apart from the bundled libraries, which
/// are IronPLC's own (`REQ-ARC-sources-001`).
pub fn load(
    paths: &[PathBuf],
    compiler_options: CompilerOptions,
    libraries: &[LibraryName],
    ignored_libraries: &[LibraryName],
    access: &FileAccess,
) -> (SourceProject, Vec<Diagnostic>) {
    trace!("Reading paths {paths:?}");
    let mut files: Vec<PathBuf> = vec![];
    // Explicit `--library` activation, plus any libraries discovered project
    // files reference. The explicit set is applied first so it takes
    // precedence in ordering; discovered libraries are appended, deduplicated.
    let mut activated_libraries: Vec<LibraryName> = libraries.to_vec();
    let mut diagnostics: Vec<Diagnostic> = vec![];
    // References are resolved once every path is known, because a project
    // named on the command line satisfies another's reference to it
    // (`REQ-CL-sources-009`).
    let mut references: Vec<LibraryReference> = vec![];
    let mut projects: Vec<NamedProject> = vec![];

    for path in paths {
        let mut found = enumerate_files(path, access);
        files.append(&mut found.files);
        references.append(&mut found.references);
        projects.append(&mut found.projects);
        diagnostics.extend(found.diagnostics);
    }
    let project_names: Vec<String> = projects.iter().map(|p| p.name.clone()).collect();

    // A reference the caller named with `--ignore-library` activates nothing
    // and reports nothing (`REQ-CL-sources-010`); `--library` is not affected.
    let (discovered_libraries, library_diagnostics) = LibraryRegistry::bundled()
        .resolve_references_with(&references, &project_names, ignored_libraries);
    for library in discovered_libraries {
        if !activated_libraries.contains(&library) {
            activated_libraries.push(library);
        }
    }
    diagnostics.extend(library_diagnostics);

    // Create the project
    let mut project = SourceProject::with_options(compiler_options);
    project.set_activated_libraries(activated_libraries);

    for file_path in files {
        if let Err(err) = project.add_file_within(FileId::from_path(&file_path), access) {
            diagnostics.push(err);
        }
    }
    for named in &projects {
        for file_path in &named.files {
            project.set_file_project(FileId::from_path(file_path), &named.name);
        }
        project.set_project_manifest(&named.name, FileId::from_path(&named.manifest));
    }

    (project, diagnostics)
}

/// Enumerates all files at the path.
///
/// Project discovery decides what the path means -- a `.sln`/`.plcproj`
/// or the folder holding one is a TwinCAT project, a `plc.xml` or its
/// folder is a Beremiz project, and anything else is enumerated as loose
/// source files. Naming a manifest is how a user says which project they
/// mean when a folder holds more than one.
///
/// Discovery problems that shouldn't stop the rest of the project from
/// being enumerated (e.g. a `.plcproj` `<Compile Include="...">` entry
/// that doesn't resolve to a real file) are returned alongside whatever
/// files DID resolve, rather than aborting enumeration entirely -- but
/// they are still genuine errors: the caller must still fail the overall
/// command if this returns any diagnostics.
fn enumerate_files(path: &PathBuf, access: &FileAccess) -> Enumerated {
    // Before anything else looks at the path, so that a refusal tells nothing
    // about it.
    if access.is_outside(path) {
        return Enumerated::failed(vec![access.outside(path, path)]);
    }

    // Get the canonical path so that error messages are unambiguous
    let path = match canonicalize(path) {
        Ok(path) => path,
        Err(e) => {
            return Enumerated::failed(diagnostic(
                Problem::CannotCanonicalizePath,
                path,
                format!("{}, {}", path.display(), e),
            ));
        }
    };

    // Determine what kind of path we have.
    let metadata = match metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) => {
            return Enumerated::failed(diagnostic(
                Problem::CannotReadMetadata,
                &path,
                e.to_string(),
            ));
        }
    };
    if metadata.is_symlink() {
        return Enumerated::failed(diagnostic(
            Problem::SymlinkUnsupported,
            &path,
            String::from(""),
        ));
    }

    enumerate_project(discover_within(&path, access))
}

/// What enumerating one path found.
struct Enumerated {
    files: Vec<PathBuf>,
    /// The library references the path's project declares, unresolved.
    references: Vec<LibraryReference>,
    /// The projects the path holds, each with the files it brought.
    projects: Vec<NamedProject>,
    diagnostics: Vec<Diagnostic>,
}

impl Enumerated {
    fn failed(diagnostics: Vec<Diagnostic>) -> Self {
        Enumerated {
            files: vec![],
            references: vec![],
            projects: vec![],
            diagnostics,
        }
    }
}

/// Flattens a discovered project into the files, library references, and
/// problems [`enumerate_files`] reports.
///
/// Resolving the references is left to the caller, which knows every project
/// being loaded together.
fn enumerate_project(discovered: Result<DiscoveredProject, Diagnostic>) -> Enumerated {
    match discovered {
        Ok(project) => Enumerated {
            files: project.files,
            references: project.library_references,
            projects: project.projects,
            diagnostics: project.errors,
        },
        Err(e) => Enumerated::failed(vec![e]),
    }
}

fn diagnostic(problem: Problem, path: &Path, message: String) -> Vec<Diagnostic> {
    vec![Diagnostic::problem(
        problem,
        Label::file(FileId::from_path(path), message),
    )]
}
