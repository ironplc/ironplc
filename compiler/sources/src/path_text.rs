//! Comparing and joining paths by their text alone.
//!
//! Two questions about case come up, and both are answered here. A path a
//! TwinCAT project file declares is matched ignoring case on every platform,
//! because TwinCAT runs only on Windows ([`same_name_ignoring_case`]). A path
//! on this computer is compared as its filesystem usually does
//! ([`is_within`]): ignoring case on Windows and macOS, and exactly on Linux.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

/// Whether the host's filesystems usually ignore the case of a name.
const HOST_IGNORES_CASE: bool = cfg!(any(windows, target_os = "macos"));

/// Whether `a` and `b` are one name when case is ignored.
///
/// Case is compared by Unicode lowercase, which is close to, but not the
/// same as, the upper-case table NTFS uses. A name that is not valid Unicode
/// equals only itself.
pub(crate) fn same_name_ignoring_case(a: &OsStr, b: &OsStr) -> bool {
    a == b
        || matches!((a.to_str(), b.to_str()), (Some(a), Some(b))
            if a.to_lowercase() == b.to_lowercase())
}

/// Whether the text of `path` names `folder` or something below it, by the
/// host's usual rule for case. Links are not followed, and a filesystem may
/// have another rule, so only the resolved path says where a file is.
pub(crate) fn is_within(path: &Path, folder: &Path) -> bool {
    is_within_by(path, folder, HOST_IGNORES_CASE)
}

fn is_within_by(path: &Path, folder: &Path, ignore_case: bool) -> bool {
    let mut parts = path.components();
    folder.components().all(|expected| {
        parts.next().is_some_and(|part| {
            part == expected
                || (ignore_case && same_name_ignoring_case(part.as_os_str(), expected.as_os_str()))
        })
    })
}

/// `path` with each `.` and `..` resolved from its text.
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        push_lexically(&mut normalized, component);
    }
    normalized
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
pub(crate) fn push_lexically(path: &mut PathBuf, component: Component) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::same("/a/b", "/a/b", true, true)]
    #[case::below("/a/b/c", "/a/b", true, true)]
    #[case::above("/a", "/a/b", false, false)]
    #[case::longer_name("/a/bc", "/a/b", false, false)]
    #[case::other_case("/A/b/c", "/a/B", true, false)]
    fn is_within_by_when_case_differs_then_follows_rule(
        #[case] path: &str,
        #[case] folder: &str,
        #[case] ignoring: bool,
        #[case] exactly: bool,
    ) {
        let (path, folder) = (Path::new(path), Path::new(folder));

        assert_eq!(is_within_by(path, folder, true), ignoring);
        assert_eq!(is_within_by(path, folder, false), exactly);
    }

    #[rstest]
    #[case("/a/./b/../c", "/a/c")]
    #[case("../a", "../a")]
    fn normalize_when_dots_then_resolved_from_text(#[case] path: &str, #[case] expected: &str) {
        assert_eq!(normalize(Path::new(path)), Path::new(expected));
    }
}
