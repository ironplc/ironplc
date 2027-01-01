//! Which files loading a project may read.
//!
//! The command line and the language server read whatever their user names.
//! The MCP server reads on behalf of an agent, so it is held to folders its
//! user named (`REQ-ARC-sources-001`). Every read, listing and existence test
//! that discovery and loading make goes through [`FileAccess`], so a project
//! file cannot reach outside those folders with `..`, an absolute path or a
//! symbolic link, and a refusal does not tell whether the file exists.

use std::fs::{self, ReadDir};
use std::io;
use std::path::{Component, Path, PathBuf};

use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_problems::Problem;

/// The files loading a project may read.
#[derive(Clone, Debug)]
pub struct FileAccess {
    /// The folders that may be read, or `None` when every file may be.
    folders: Option<Vec<AllowedFolder>>,
}

/// A folder that may be read.
#[derive(Clone, Debug)]
struct AllowedFolder {
    /// The folder as named, made absolute: the spelling a caller uses.
    named: PathBuf,
    /// The folder with its symbolic links resolved.
    real: PathBuf,
}

/// Why a file cannot be used.
#[derive(Debug)]
pub enum AccessError {
    /// It is outside the folders that may be read.
    Outside,
    /// The filesystem reported a problem, such as that it does not exist.
    Io(io::Error),
}

impl FileAccess {
    /// Access to every file.
    pub fn unrestricted() -> Self {
        FileAccess { folders: None }
    }

    /// Access to the files in `folders`, and below them, only.
    ///
    /// Returns an error naming the first folder that is not an existing
    /// directory. A relative folder is taken from the working directory.
    pub fn within<P: AsRef<Path>>(folders: &[P]) -> Result<Self, String> {
        let folders = folders
            .iter()
            .map(|folder| {
                let folder = folder.as_ref();
                let allowed = std::path::absolute(folder)
                    .and_then(|named| {
                        Ok(AllowedFolder {
                            named: normalize(&named),
                            real: fs::canonicalize(folder)?,
                        })
                    })
                    .map_err(|e| format!("{}: {e}", folder.display()))?;
                match allowed.real.is_dir() {
                    true => Ok(allowed),
                    false => Err(format!("{}: not a folder", folder.display())),
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(FileAccess {
            folders: Some(folders),
        })
    }

    /// The folders that may be read, as they were named. Empty when access is
    /// unrestricted.
    pub fn folders(&self) -> Vec<&Path> {
        self.folders
            .iter()
            .flatten()
            .map(|folder| folder.named.as_path())
            .collect()
    }

    /// Whether `path` is outside the folders that may be read, whether or not
    /// it exists.
    pub fn is_outside(&self, path: &Path) -> bool {
        matches!(self.admit(path), Err(AccessError::Outside))
    }

    /// Whether `path` may be read and exists.
    pub fn exists(&self, path: &Path) -> bool {
        self.admit(path).is_ok_and(|path| path.exists())
    }

    /// Whether `path` may be read and is a file.
    pub fn is_file(&self, path: &Path) -> bool {
        self.admit(path).is_ok_and(|path| path.is_file())
    }

    /// Whether `path` may be read and is a directory.
    pub fn is_dir(&self, path: &Path) -> bool {
        self.admit(path).is_ok_and(|path| path.is_dir())
    }

    /// The entries of the directory `dir`.
    pub fn read_dir(&self, dir: &Path) -> Result<ReadDir, AccessError> {
        // Listed by the path given, so that the entries keep its spelling.
        self.admit(dir)?;
        fs::read_dir(dir).map_err(AccessError::Io)
    }

    /// The bytes of the file `path`.
    pub fn read(&self, path: &Path) -> Result<Vec<u8>, AccessError> {
        let path = self.admit(path)?;
        // A device or a pipe could block the caller for ever.
        if self.folders.is_some() && !path.is_file() {
            return Err(AccessError::Io(io::Error::other("not a regular file")));
        }
        fs::read(path).map_err(AccessError::Io)
    }

    /// The UTF-8 text of the file `path`.
    pub fn read_to_string(&self, path: &Path) -> Result<String, AccessError> {
        String::from_utf8(self.read(path)?).map_err(|_| {
            AccessError::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "stream did not contain valid UTF-8",
            ))
        })
    }

    /// The P6015 diagnostic for `named`, a path outside the folders that may
    /// be read, reported on `reported_on`: the project file that names it, or
    /// the path itself when a caller named it.
    pub fn outside(&self, reported_on: &Path, named: &Path) -> Diagnostic {
        let folders: Vec<String> = self
            .folders()
            .iter()
            .map(|folder| folder.display().to_string())
            .collect();
        Diagnostic::problem(
            Problem::PathOutsideAllowedFolders,
            Label::file(
                FileId::from_path(reported_on),
                format!(
                    "{} is not in an allowed folder ({})",
                    named.display(),
                    folders.join(", ")
                ),
            ),
        )
    }

    /// The path to use for `path`, when it may be read and exists.
    ///
    /// With access limited to some folders, that is the path with its
    /// symbolic links resolved, so what is opened is what was tested.
    fn admit(&self, path: &Path) -> Result<PathBuf, AccessError> {
        let Some(folders) = &self.folders else {
            return Ok(path.to_path_buf());
        };

        // The text of the path first, before the filesystem sees it: on
        // Windows, only looking at `\\server\share` contacts that server.
        let text = normalize(path);
        if !folders.iter().any(|folder| {
            starts_with_ignoring_case(&text, &folder.named)
                || starts_with_ignoring_case(&text, &folder.real)
        }) {
            return Err(AccessError::Outside);
        }

        // Then where it really is, which symbolic links decide.
        let is_allowed = |real: &Path| folders.iter().any(|folder| real.starts_with(&folder.real));
        let missing = match fs::canonicalize(path) {
            Ok(real) if is_allowed(&real) => return Ok(real),
            Ok(_) => return Err(AccessError::Outside),
            Err(e) => e,
        };

        // It does not resolve. Say why only when the last part of the path
        // that exists is in an allowed folder; a link that does not resolve
        // may point anywhere.
        let existing = path
            .ancestors()
            .find(|ancestor| fs::symlink_metadata(ancestor).is_ok());
        match existing.map(fs::canonicalize) {
            Some(Ok(real)) if is_allowed(&real) => Err(AccessError::Io(missing)),
            _ => Err(AccessError::Outside),
        }
    }
}

impl std::fmt::Display for AccessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AccessError::Outside => f.write_str("outside the folders that may be read"),
            AccessError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// `path` with each `.` and `..` resolved from its text alone.
fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other),
        }
    }
    normalized
}

/// Whether `path` is `folder` or below it, ignoring case as the Windows and
/// macOS filesystems do. Where case matters, the resolved path decides.
fn starts_with_ignoring_case(path: &Path, folder: &Path) -> bool {
    let fold = |component: Component| component.as_os_str().to_string_lossy().to_lowercase();
    let mut components = path.components().map(fold);
    folder
        .components()
        .map(fold)
        .all(|expected| components.next() == Some(expected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// A tree with an allowed folder `in` and a folder `out` beside it, each
    /// holding `a.st`.
    fn tree() -> (TempDir, FileAccess) {
        let dir = TempDir::new().unwrap();
        for folder in ["in", "out"] {
            fs::create_dir(dir.path().join(folder)).unwrap();
            fs::write(dir.path().join(folder).join("a.st"), folder).unwrap();
        }
        let access = FileAccess::within(&[dir.path().join("in")]).unwrap();
        (dir, access)
    }

    #[test]
    fn read_when_in_allowed_folder_then_returns_text() {
        let (dir, access) = tree();

        let text = access.read_to_string(&dir.path().join("in/a.st")).unwrap();

        assert_eq!(text, "in");
    }

    #[test]
    fn is_outside_when_outside_then_true_whether_or_not_it_exists() {
        let (dir, access) = tree();

        for path in ["out/a.st", "out/missing.st", "in/../out/a.st", "in2", "."] {
            assert!(access.is_outside(&dir.path().join(path)), "{path}");
        }
        assert!(access.is_outside(Path::new("a.st")));
    }

    #[test]
    fn read_when_missing_in_allowed_folder_then_not_found() {
        let (dir, access) = tree();

        let result = access.read(&dir.path().join("in/missing/a.st"));

        assert!(matches!(result, Err(AccessError::Io(e)) if e.kind() == io::ErrorKind::NotFound));
    }

    #[test]
    fn read_when_directory_then_error() {
        let (dir, access) = tree();

        let result = access.read(&dir.path().join("in"));

        assert!(matches!(result, Err(AccessError::Io(_))));
    }

    #[cfg(unix)]
    #[test]
    fn is_outside_when_symlink_leaves_folder_then_true() {
        use std::os::unix::fs::symlink;
        let (dir, access) = tree();
        symlink(dir.path().join("out"), dir.path().join("in/link")).unwrap();
        symlink(dir.path().join("out/no.st"), dir.path().join("in/dangling")).unwrap();

        for path in [
            "in/link",
            "in/link/a.st",
            "in/link/missing.st",
            "in/dangling",
        ] {
            assert!(access.is_outside(&dir.path().join(path)), "{path}");
        }
        assert!(access.read_dir(&dir.path().join("in/link")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn read_when_symlink_stays_in_folder_then_returns_text() {
        use std::os::unix::fs::symlink;
        let (dir, access) = tree();
        symlink(dir.path().join("in/a.st"), dir.path().join("in/b.st")).unwrap();

        let text = access.read_to_string(&dir.path().join("in/b.st")).unwrap();

        assert_eq!(text, "in");
    }

    #[cfg(unix)]
    #[test]
    fn read_when_allowed_folder_is_symlink_then_either_spelling_is_allowed() {
        use std::os::unix::fs::symlink;
        let (dir, _) = tree();
        symlink(dir.path().join("in"), dir.path().join("alias")).unwrap();
        let access = FileAccess::within(&[dir.path().join("alias")]).unwrap();
        let real = fs::canonicalize(dir.path().join("in")).unwrap();

        assert!(access.is_file(&dir.path().join("alias/a.st")));
        assert!(access.is_file(&real.join("a.st")));
    }

    #[test]
    fn within_when_folder_missing_or_file_then_error() {
        let (dir, _) = tree();

        assert!(FileAccess::within(&[dir.path().join("missing")]).is_err());
        assert!(FileAccess::within(&[dir.path().join("in/a.st")]).is_err());
    }

    #[test]
    fn is_outside_when_no_folder_allowed_then_true() {
        let (dir, _) = tree();
        let access = FileAccess::within::<&Path>(&[]).unwrap();

        assert!(access.is_outside(&dir.path().join("in/a.st")));
    }

    #[test]
    fn unrestricted_when_any_path_then_not_outside() {
        let (dir, _) = tree();

        assert!(!FileAccess::unrestricted().is_outside(&dir.path().join("out/missing.st")));
    }
}
