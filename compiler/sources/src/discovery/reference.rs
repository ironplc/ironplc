//! A path that one project file names, and where in the file it does.
//!
//! A problem with such a path is a mistake in the file that names it, so it
//! is reported there, on the text that names it, with that text in the
//! message (`REQ-TPD-sources-013`).

use std::ops::Range;
use std::path::{Path, PathBuf};

use ironplc_dsl::core::{FileId, SourceSpan};
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_problems::Problem;

use super::declared_path::{ambiguous_reason, resolve_declared_path, DeclaredPath};
use crate::file_access::FileAccess;

/// A path a project file names, resolved.
#[derive(Debug)]
pub(super) struct Reference {
    /// The path the text leads to. It need not exist.
    pub path: PathBuf,
    /// Where the project file names it.
    pub named_at: NamedAt,
}

/// The text in a project file that names a path.
#[derive(Clone, Debug)]
pub(super) struct NamedAt {
    manifest: PathBuf,
    /// The text, as the file holds it.
    text: String,
    /// The bytes of the file's text it covers, after any byte order mark.
    range: Range<usize>,
}

impl NamedAt {
    /// The `part` of `content`, the text of `manifest`. `part` must be a
    /// slice of `content`.
    pub fn slice(manifest: &Path, content: &str, part: &str) -> Self {
        let start = (part.as_ptr() as usize).saturating_sub(content.as_ptr() as usize);
        NamedAt {
            manifest: manifest.to_path_buf(),
            text: part.to_string(),
            range: start..start + part.len(),
        }
    }

    /// The value of `attribute` in the XML file `manifest`.
    pub fn attribute(manifest: &Path, attribute: roxmltree::Attribute) -> Self {
        NamedAt {
            manifest: manifest.to_path_buf(),
            text: attribute.value().to_string(),
            range: attribute.range_value(),
        }
    }

    /// The text that names the path.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Resolves the path, `declared`, from the folder of the project file,
    /// ignoring case the way TwinCAT's filesystem does
    /// (`REQ-TPD-sources-004`). `declared` is the text here, or a path made
    /// from it.
    ///
    /// A path that names nothing is returned as written, for the caller to
    /// report. One that `access` does not allow is reported here, and so is
    /// one that matches more than one file, as `ambiguous`.
    pub fn resolve(
        self,
        declared: &str,
        access: &FileAccess,
        ambiguous: Problem,
    ) -> Result<Reference, Diagnostic> {
        let folder = self.manifest.parent().unwrap_or(&self.manifest);
        match resolve_declared_path(folder, declared, access) {
            DeclaredPath::Found(path) | DeclaredPath::Missing(path) => Ok(Reference {
                path,
                named_at: self,
            }),
            DeclaredPath::Outside(path) => Err(self.problem(
                Problem::PathOutsideAllowedFolders,
                format!(
                    "`{}` names {}, which {}",
                    self.text,
                    path.display(),
                    access.not_allowed()
                ),
            )),
            DeclaredPath::Ambiguous(candidates) => Err(self.problem(
                ambiguous,
                format!(
                    "Referenced file is ambiguous: {}",
                    ambiguous_reason(declared, &candidates)
                ),
            )),
        }
    }

    /// A problem with the path, reported on the text that names it.
    pub fn problem(&self, problem: Problem, message: String) -> Diagnostic {
        let span = SourceSpan::range(self.range.start, self.range.end)
            .with_file_id(&FileId::from_path(&self.manifest));
        Diagnostic::problem(problem, Label::span(span, message))
    }
}

impl Reference {
    /// Requires the path to exist, and otherwise reports `problem` on the
    /// file that names it (`REQ-TPD-sources-010`): the mistake is there, and
    /// it is a file an editor can open.
    pub fn require_exists(&self, problem: Problem, access: &FileAccess) -> Result<(), Diagnostic> {
        if access.exists(&self.path) {
            return Ok(());
        }
        Err(self.named_at.problem(
            problem,
            format!(
                "{} names {}, which does not exist",
                self.named_at.manifest.display(),
                self.path.display()
            ),
        ))
    }
}
