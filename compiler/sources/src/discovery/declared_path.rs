//! Resolving a path that a TwinCAT manifest declares.
//!
//! Every TwinCAT manifest names the next file by a relative,
//! Windows-style path: a `.sln` names its `.tsproj` files, a `.tsproj`
//! names its `.plcproj` files through `PrjFilePath`, either directly or
//! through an `.xti` file, and a `.plcproj` names its source files through
//! `<Compile Include>`. All of them are resolved the same way, here.
//!
//! TwinCAT runs only on Windows, whose filesystem ignores case, so a
//! declared path that differs from the file on disk only by case works
//! there. Resolution ignores case in the same way, so the project behaves
//! the same on a case-sensitive filesystem (`REQ-TPD-sources-002`). See
//! `specs/design/twincat-project-discovery.md`.

#[cfg(test)]
use std::fs;
use std::{
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};

use crate::file_access::FileAccess;

/// What a declared path resolves to.
#[derive(Debug, PartialEq)]
pub(super) enum DeclaredPath {
    /// An entry exists for the declared path, either exactly as written
    /// or ignoring case. Holds the path to it as named on disk.
    Found(PathBuf),
    /// Nothing exists for the declared path. Holds the path as written,
    /// joined to the manifest's directory, for the caller to report.
    Missing(PathBuf),
    /// A component of the declared path matches more than one entry
    /// ignoring case, and none exactly. Holds the candidates, sorted.
    Ambiguous(Vec<PathBuf>),
    /// The declared path leaves the folders that may be read. Holds the
    /// path as far as it was resolved.
    Outside(PathBuf),
}

/// Resolve `declared`, a path as written in a TwinCAT manifest, against
/// `base`, the directory of the manifest that declares it.
///
/// Windows-style `\` separators are normalized to `/`, and each `..` is
/// resolved against the component before it (`REQ-TPD-sources-008`). The
/// path is used as written when it exists (`REQ-TPD-sources-001`);
/// otherwise each component is matched ignoring case
/// (`REQ-TPD-sources-002`), and a component with more than one such match
/// is ambiguous (`REQ-TPD-sources-003`). A path that leaves the folders
/// `access` allows is not followed (`REQ-ARC-sources-001`).
pub(super) fn resolve_declared_path(
    base: &Path,
    declared: &str,
    access: &FileAccess,
) -> DeclaredPath {
    let normalized = declared.replace('\\', "/");
    let as_written = join_lexically(base, &normalized);
    if access.is_outside(&as_written) {
        return DeclaredPath::Outside(as_written);
    }
    if access.exists(&as_written) {
        return DeclaredPath::Found(as_written);
    }

    let mut resolved = base.to_path_buf();
    for component in Path::new(&normalized).components() {
        match component {
            Component::Normal(name) => match match_entry(&resolved, name, access) {
                EntryMatch::One(path) if access.is_outside(&path) => {
                    return DeclaredPath::Outside(path)
                }
                EntryMatch::One(path) => resolved = path,
                EntryMatch::None => return DeclaredPath::Missing(as_written),
                EntryMatch::Many(candidates) => return DeclaredPath::Ambiguous(candidates),
            },
            // `.`, `..`, and the root of an absolute path name no entry to
            // match.
            other => push_lexically(&mut resolved, other),
        }
    }
    DeclaredPath::Found(resolved)
}

/// Join `relative` onto `base` one component at a time, the way
/// [`push_lexically`] adds each.
fn join_lexically(base: &Path, relative: &str) -> PathBuf {
    let mut path = base.to_path_buf();
    for component in Path::new(relative).components() {
        push_lexically(&mut path, component);
    }
    path
}

/// Add `component` to `path`, resolving `..` against the component before
/// it rather than through the filesystem.
///
/// TwinCAT writes these paths on Windows, which resolves `..` from the text
/// of the path, so this names the file TwinCAT means even where a
/// directory on the way is a link. It also keeps the detour out of every
/// path IronPLC reports: an `.xti` names its project from inside
/// `_Config/PLC/` (`..\..\Runtime\Runtime.plcproj`), and each source
/// file of that project would otherwise be reported under
/// `_Config/PLC/../../`. A `..` with no named component before it to
/// resolve against is kept, so the path still names the same file.
fn push_lexically(path: &mut PathBuf, component: Component) {
    match component {
        Component::CurDir => {}
        Component::ParentDir
            if matches!(path.components().next_back(), Some(Component::Normal(_))) =>
        {
            path.pop();
        }
        other => path.push(other.as_os_str()),
    }
}

/// The reason to give when a declared path is ambiguous, naming every
/// candidate so the user can see which entries to rename.
pub(super) fn ambiguous_reason(declared: &str, candidates: &[PathBuf]) -> String {
    let candidates: Vec<String> = candidates
        .iter()
        .map(|candidate| candidate.display().to_string())
        .collect();
    format!(
        "{declared} matches more than one entry that differs only in case: {}",
        candidates.join(", ")
    )
}

/// How one declared path component matches the entries of a directory.
enum EntryMatch {
    None,
    One(PathBuf),
    Many(Vec<PathBuf>),
}

/// Match `name` against the entries of `dir`: exactly when an entry
/// exists as written, otherwise ignoring case.
///
/// Case is compared by Unicode lowercase, which is close to, but not the
/// same as, the upper-case table NTFS uses. A name that is not valid
/// Unicode is only ever matched exactly.
fn match_entry(dir: &Path, name: &OsStr, access: &FileAccess) -> EntryMatch {
    let exact = dir.join(name);
    if access.exists(&exact) {
        return EntryMatch::One(exact);
    }

    let Some(folded) = name.to_str().map(str::to_lowercase) else {
        return EntryMatch::None;
    };
    let Ok(entries) = access.read_dir(dir) else {
        return EntryMatch::None;
    };

    let mut candidates: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|entry_name| entry_name.to_lowercase() == folded)
        })
        .map(|entry| entry.path())
        .collect();
    candidates.sort();

    match candidates.len() {
        0 => EntryMatch::None,
        1 => EntryMatch::One(candidates.remove(0)),
        _ => EntryMatch::Many(candidates),
    }
}

/// Whether the filesystem holding `dir` tells names apart by case.
///
/// The ambiguity tests need two entries that differ only in case, which
/// cannot exist on a filesystem that ignores case (the Windows and macOS
/// defaults), so they run only where this holds.
#[cfg(test)]
pub(crate) fn is_case_sensitive(dir: &Path) -> bool {
    let probe = dir.join("case_probe");
    fs::write(&probe, "").unwrap();
    let sensitive = !dir.join("CASE_PROBE").exists();
    fs::remove_file(probe).unwrap();
    sensitive
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// Resolves with no limit on what may be read.
    fn resolve_declared_path(base: &Path, declared: &str) -> DeclaredPath {
        super::resolve_declared_path(base, declared, &FileAccess::unrestricted())
    }

    /// A temporary directory holding an empty file at each of `files`
    /// (`/`-separated, relative), creating parent directories as needed.
    ///
    /// Built at test time rather than checked in: a checked-in tree with
    /// two names that differ only in case cannot be cloned onto a
    /// filesystem that ignores case.
    fn tree_with(files: &[&str]) -> TempDir {
        let dir = TempDir::new().unwrap();
        for file in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        dir
    }

    /// Whether `resolved` names the same file as `relative` under `dir`.
    ///
    /// Compared by canonical path: on a filesystem that ignores case the
    /// exact lookup succeeds and keeps the declared spelling, so the path
    /// itself differs by platform while the file it names does not.
    fn names_file(resolved: &DeclaredPath, dir: &TempDir, relative: &str) -> bool {
        let DeclaredPath::Found(path) = resolved else {
            return false;
        };
        fs::canonicalize(path).unwrap() == fs::canonicalize(dir.path().join(relative)).unwrap()
    }

    #[test]
    fn resolve_declared_path_when_exact_match_then_found_as_written() {
        let dir = tree_with(&["POUs/MAIN.TcPOU"]);

        let resolved = resolve_declared_path(dir.path(), r"POUs\MAIN.TcPOU");

        assert_eq!(
            resolved,
            DeclaredPath::Found(dir.path().join("POUs/MAIN.TcPOU"))
        );
    }

    #[test]
    fn resolve_declared_path_when_file_name_differs_by_case_then_found() {
        let dir = tree_with(&["POUs/FB_Eq2Hor.TcPOU"]);

        let resolved = resolve_declared_path(dir.path(), r"POUs\FB_EQ2HOR.TcPOU");

        assert!(names_file(&resolved, &dir, "POUs/FB_Eq2Hor.TcPOU"));
    }

    #[test]
    fn resolve_declared_path_when_directory_differs_by_case_then_found() {
        let dir = tree_with(&["Pous/Function_Blocks/MAIN.TcPOU"]);

        let resolved = resolve_declared_path(dir.path(), r"POUS\FUNCTION_BLOCKS\main.tcpou");

        assert!(names_file(
            &resolved,
            &dir,
            "Pous/Function_Blocks/MAIN.TcPOU"
        ));
    }

    #[test]
    fn resolve_declared_path_when_parent_segment_and_case_differs_then_found() {
        let dir = tree_with(&["Shared/Types.TcDUT", "Project/project.plcproj"]);

        let resolved = resolve_declared_path(&dir.path().join("Project"), r"..\SHARED\types.TcDUT");

        assert!(names_file(&resolved, &dir, "Shared/Types.TcDUT"));
    }

    #[test]
    fn resolve_declared_path_when_parent_segments_then_resolved_against_preceding_components() {
        let dir = tree_with(&["Runtime/Runtime.plcproj", "_Config/PLC/Runtime.xti"]);

        let resolved = resolve_declared_path(
            &dir.path().join("_Config/PLC"),
            r"..\..\Runtime\Runtime.plcproj",
        );

        assert_eq!(
            resolved,
            DeclaredPath::Found(dir.path().join("Runtime/Runtime.plcproj"))
        );
    }

    #[test]
    fn resolve_declared_path_when_parent_segments_and_nothing_matches_then_missing_resolved() {
        let dir = tree_with(&[]);

        let resolved = resolve_declared_path(&dir.path().join("a/b"), r"..\c\.\d.plcproj");

        assert_eq!(
            resolved,
            DeclaredPath::Missing(dir.path().join("a/c/d.plcproj"))
        );
    }

    #[test]
    fn join_lexically_when_relative_base_exhausted_then_keeps_parent_segments() {
        // Nothing left to resolve `..` against in a relative base: the
        // segment stays, so the path still names the same file.
        let path = join_lexically(Path::new("a"), "../../b.plcproj");

        assert_eq!(path, PathBuf::from("../b.plcproj"));
    }

    #[test]
    fn resolve_declared_path_when_case_differs_on_case_sensitive_filesystem_then_on_disk_name() {
        let dir = tree_with(&["POUs/FB_Eq2Hor.TcPOU"]);
        if !is_case_sensitive(dir.path()) {
            return;
        }

        let resolved = resolve_declared_path(dir.path(), r"pous\FB_EQ2HOR.TcPOU");

        assert_eq!(
            resolved,
            DeclaredPath::Found(dir.path().join("POUs/FB_Eq2Hor.TcPOU"))
        );
    }

    #[test]
    fn resolve_declared_path_when_nothing_matches_then_missing_as_written() {
        let dir = tree_with(&["POUs/MAIN.TcPOU"]);

        let resolved = resolve_declared_path(dir.path(), r"POUs\OTHER.TcPOU");

        assert_eq!(
            resolved,
            DeclaredPath::Missing(dir.path().join("POUs/OTHER.TcPOU"))
        );
    }

    #[test]
    fn resolve_declared_path_when_directory_missing_then_missing_as_written() {
        let dir = tree_with(&[]);

        let resolved = resolve_declared_path(dir.path(), r"POUs\MAIN.TcPOU");

        assert_eq!(
            resolved,
            DeclaredPath::Missing(dir.path().join("POUs/MAIN.TcPOU"))
        );
    }

    #[test]
    fn resolve_declared_path_when_two_entries_differ_only_by_case_then_ambiguous() {
        let dir = tree_with(&["POUs/Main.TcPOU", "POUs/main.TcPOU"]);
        if !is_case_sensitive(dir.path()) {
            return;
        }

        let resolved = resolve_declared_path(dir.path(), r"POUs\MAIN.TcPOU");

        assert_eq!(
            resolved,
            DeclaredPath::Ambiguous(vec![
                dir.path().join("POUs/Main.TcPOU"),
                dir.path().join("POUs/main.TcPOU"),
            ])
        );
    }

    #[test]
    fn resolve_declared_path_when_variants_exist_and_one_is_exact_then_exact() {
        let dir = tree_with(&["POUs/MAIN.TcPOU", "POUs/main.TcPOU"]);
        if !is_case_sensitive(dir.path()) {
            return;
        }

        let resolved = resolve_declared_path(dir.path(), r"POUs\MAIN.TcPOU");

        assert_eq!(
            resolved,
            DeclaredPath::Found(dir.path().join("POUs/MAIN.TcPOU"))
        );
    }

    #[test]
    fn ambiguous_reason_when_candidates_then_names_each() {
        let reason = ambiguous_reason(
            r"POUs\MAIN.TcPOU",
            &[
                PathBuf::from("/p/POUs/Main.TcPOU"),
                PathBuf::from("/p/POUs/main.TcPOU"),
            ],
        );

        assert!(reason.starts_with(r"POUs\MAIN.TcPOU matches more than one entry"));
        assert!(reason.contains("Main.TcPOU"));
        assert!(reason.contains("main.TcPOU"));
    }
}
