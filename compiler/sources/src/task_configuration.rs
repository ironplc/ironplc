//! Gathers the task files of each TwinCAT project into one configuration.
//!
//! A task file (`.TcTTO`) reads as a configuration of its own, named after
//! its task (see `parsers::twincat_parser::task`). The tasks of one PLC
//! project are one application, so the configurations of a project's task
//! files become one `CONFIGURATION`, holding one `RESOURCE` that runs every
//! task, named after the project (REQ-TTF-sources-008). A task file that
//! belongs to no project, such as task file text given to the playground,
//! keeps the configuration it read as.
//!
//! See `specs/design/twincat-task-files.md`.

use std::collections::HashMap;
use std::path::Path;

use ironplc_dsl::{
    common::{Library, LibraryElementKind},
    configuration::{ConfigurationDeclaration, ResourceDeclaration},
    core::{FileId, Id, SourceSpan},
};

use crate::parsers::twincat_parser::RESOURCE_TYPE;

/// Whether `file_id` names a task file: its extension is `.TcTTO`, compared
/// ignoring case (REQ-TTF-sources-001).
pub(crate) fn is_task_file(file_id: &FileId) -> bool {
    Path::new(&file_id.to_string())
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("tctto"))
}

/// The one resource of the configuration a task file read as, or `None` when
/// `library` is not shaped as a task file reads.
fn task_file_resource(library: &Library) -> Option<&ResourceDeclaration> {
    match library.elements.as_slice() {
        [LibraryElementKind::ConfigurationDeclaration(configuration)] => {
            match configuration.resource_decl.as_slice() {
                [resource] => Some(resource),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The task files of the projects being analyzed, in the order each
/// project lists them.
#[derive(Default)]
pub(crate) struct ProjectTaskFiles<'a> {
    /// The projects, in the order their first file was recorded, each with
    /// its task files' resources, keyed by the position the file was
    /// recorded at.
    projects: Vec<(&'a str, Vec<(usize, &'a ResourceDeclaration)>)>,
}

impl<'a> ProjectTaskFiles<'a> {
    /// Takes `library`, read from `file_id`, when it is a task file of a
    /// project. Returns `library` back when it is not, to be analyzed as it
    /// is.
    ///
    /// `project` is the file's project and the position the file was
    /// recorded at among every project's files.
    pub(crate) fn take(
        &mut self,
        file_id: &FileId,
        project: Option<(&'a str, usize)>,
        library: &'a Library,
    ) -> Option<&'a Library> {
        let (Some((project, position)), true) = (project, is_task_file(file_id)) else {
            return Some(library);
        };
        let Some(resource) = task_file_resource(library) else {
            return Some(library);
        };
        match self.projects.iter_mut().find(|(name, _)| *name == project) {
            Some((_, resources)) => resources.push((position, resource)),
            None => self.projects.push((project, vec![(position, resource)])),
        }
        None
    }

    /// One configuration per project that has a task file
    /// (REQ-TTF-sources-008), in the order the projects were first recorded,
    /// as given by `project_positions`.
    ///
    /// The configuration and its resource have no text of their own. They
    /// are labelled at the project's manifest, from `manifests`, or at its
    /// first task file when its manifest is not known.
    pub(crate) fn configurations(
        mut self,
        project_positions: &HashMap<&str, usize>,
        manifests: &HashMap<String, FileId>,
    ) -> Vec<Library> {
        self.projects
            .sort_by_key(|(name, _)| project_positions.get(name).copied().unwrap_or(usize::MAX));
        self.projects
            .into_iter()
            .map(|(project, mut resources)| {
                resources.sort_by_key(|(position, _)| *position);
                let file_id = manifests.get(project).cloned().unwrap_or_else(|| {
                    resources
                        .first()
                        .map(|(_, resource)| resource.name.span.file_id.clone())
                        .unwrap_or_default()
                });
                configuration(project, file_id, resources.into_iter().map(|(_, r)| r))
            })
            .collect()
    }
}

/// The configuration named `project`, labelled in `file_id`, whose one
/// resource runs the tasks and program instances of `resources`.
fn configuration<'a>(
    project: &str,
    file_id: FileId,
    resources: impl Iterator<Item = &'a ResourceDeclaration>,
) -> Library {
    let span = SourceSpan {
        start: 0,
        end: 0,
        file_id,
    };
    let name = Id::from(project).with_position(span.clone());
    let mut tasks = Vec::new();
    let mut programs = Vec::new();
    for resource in resources {
        tasks.extend(resource.tasks.iter().cloned());
        programs.extend(resource.programs.iter().cloned());
    }
    Library {
        elements: vec![LibraryElementKind::ConfigurationDeclaration(
            ConfigurationDeclaration {
                name: name.clone(),
                global_var: vec![],
                resource_decl: vec![ResourceDeclaration {
                    name,
                    resource: Id::from(RESOURCE_TYPE).with_position(span),
                    global_vars: vec![],
                    tasks,
                    programs,
                }],
                fb_inits: vec![],
                located_var_inits: vec![],
            },
        )],
    }
}

#[cfg(test)]
mod tests;
