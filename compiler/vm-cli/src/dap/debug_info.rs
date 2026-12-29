//! The single Layer-1-coupled corner of the DAP server.
//!
//! Everything that maps between the debugger's `(FunctionId, bytecode_offset)`
//! space and *source* coordinates — source line → offset for breakpoints and
//! frame → name/source location for stack traces — lives here and nowhere
//! else. The rest of the server speaks only in resolved values, so the line
//! map, FUNC_NAME and the source file table are a dependency of exactly one
//! module. Variables are resolved by [`scopes`](super::scopes).

use std::path::{Path, PathBuf};

use ironplc_container::debug_section::{DebugSection, SourceFileEntry};
use ironplc_container::{FunctionId, SourceColumn, SourceFileId, SourceLine};

/// A source breakpoint resolved against the line map.
#[derive(Debug, PartialEq, Eq)]
pub struct ResolvedBreakpoint {
    /// The source line the breakpoint actually bound to — the requested
    /// line, or the next executable line when the requested one has no code
    /// (the standard "snap forward" debugger behavior).
    pub line: SourceLine,
    /// The bytecode locations to arm: for each function with code on the
    /// bound line, the smallest bytecode offset on that line.
    pub locations: Vec<(FunctionId, usize)>,
}

/// A stack frame resolved against FUNC_NAME and the line map.
#[derive(Debug, PartialEq, Eq)]
pub struct FrameInfo {
    /// The POU name from FUNC_NAME, or `function {id}` when unnamed.
    pub name: String,
    /// Source line of the paused instruction; `SourceLine(0)` ("unknown")
    /// when the line map has no entry for it.
    pub line: SourceLine,
    /// Source column; `SourceColumn(0)` when unknown.
    pub column: SourceColumn,
    /// `(file name, recorded path)` from the source file table, when the
    /// line map hit carries a resolvable `file_id`.
    pub source: Option<(String, String)>,
}

/// Resolve a source breakpoint to the line it binds to and the
/// `(function, bytecode offset)` locations that should be armed for it.
///
/// Returns `None` (an unverified breakpoint) when the container has no line
/// map, the requested path does not match any recorded source file (see
/// [`SourceMatch`]), or no executable line exists at or after the requested
/// line.
pub fn resolve_breakpoint(
    debug: Option<&DebugSection>,
    source_path: &str,
    requested: SourceLine,
) -> Option<ResolvedBreakpoint> {
    let debug = debug?;

    // Restrict to entries from the requested file. A container without a
    // source file table predates per-file tracking: every entry is eligible.
    let file_ids: Option<Vec<SourceFileId>> = if debug.source_files.is_empty() {
        None
    } else {
        let ids = matching_source_files(&debug.source_files, source_path);
        if ids.is_empty() {
            // The breakpoint is in a file this container was not built from.
            return None;
        }
        Some(ids)
    };

    let candidates: Vec<_> = debug
        .line_map
        .iter()
        .filter(|e| {
            e.source_line.raw() != 0 // 0 = unknown line, never a bind target
                && e.source_line.raw() >= requested.raw()
                && file_ids.as_ref().is_none_or(|ids| ids.contains(&e.file_id))
        })
        .collect();

    // Snap forward to the nearest executable line.
    let bound = candidates
        .iter()
        .map(|e| e.source_line)
        .min_by_key(|line| line.raw())?;

    // Arm each function's first offset on the bound line (statement start).
    let mut locations: Vec<(FunctionId, usize)> = Vec::new();
    for entry in candidates.iter().filter(|e| e.source_line == bound) {
        let offset = usize::from(entry.bytecode_offset);
        match locations
            .iter_mut()
            .find(|(function, _)| *function == entry.function_id)
        {
            Some((_, existing)) => *existing = (*existing).min(offset),
            None => locations.push((entry.function_id, offset)),
        }
    }

    Some(ResolvedBreakpoint {
        line: bound,
        locations,
    })
}

/// How well a recorded source path matches a requested one. Ordered: a greater
/// value is a better match.
///
/// A client sends breakpoints for every file in the workspace, including files
/// the program was not built from, so a shared file name alone does not make
/// two paths the same file. Two cases have to be told apart:
///
/// - The container was built on this machine. Both paths exist here, so the
///   filesystem says whether they are the same file.
/// - The container was built elsewhere, or its sources have moved. The recorded
///   path does not exist here and says nothing about where the file is now, so
///   the file name decides.
///
/// The recorded content hash is deliberately not consulted. An edit since the
/// build, or a checkout that converts line endings, changes the hash of a file
/// that is still the right one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SourceMatch {
    /// The paths cannot be compared on this machine, but end in this many
    /// equal components. At least 1: the file name.
    SharedTail(usize),
    /// The paths name the same file.
    SameFile,
}

/// The recorded source files that a requested path refers to: those with the
/// best [`SourceMatch`], or none when no recorded file matches.
///
/// Keeping only the best match is what separates `a/main.st` from `b/main.st`
/// in a program built from both. Files that match equally well are all
/// returned, because nothing is left to choose between them.
fn matching_source_files(source_files: &[SourceFileEntry], requested: &str) -> Vec<SourceFileId> {
    let requested_on_disk = path_on_disk(requested);
    let matches: Vec<(SourceFileId, SourceMatch)> = source_files
        .iter()
        .enumerate()
        .filter_map(|(index, sf)| {
            let id = SourceFileId::new(u16::try_from(index).ok()?);
            let source_match = match_source(&sf.path, requested, requested_on_disk.as_deref())?;
            Some((id, source_match))
        })
        .collect();

    let best = matches.iter().map(|(_, source_match)| *source_match).max();
    matches
        .into_iter()
        .filter(|(_, source_match)| Some(*source_match) == best)
        .map(|(id, _)| id)
        .collect()
}

/// Matches one recorded path against the requested path, or returns `None`
/// when they are different files. `requested_on_disk` is
/// [`path_on_disk`] of `requested`.
fn match_source(
    recorded: &str,
    requested: &str,
    requested_on_disk: Option<&Path>,
) -> Option<SourceMatch> {
    if recorded == requested {
        return Some(SourceMatch::SameFile);
    }
    if let (Some(recorded), Some(requested)) = (path_on_disk(recorded), requested_on_disk) {
        let same = names_match(&recorded.to_string_lossy(), &requested.to_string_lossy());
        return same.then_some(SourceMatch::SameFile);
    }
    let shared = path_components(recorded)
        .zip(path_components(requested))
        .take_while(|(recorded, requested)| names_match(recorded, requested))
        .count();
    (shared > 0).then_some(SourceMatch::SharedTail(shared))
}

/// The canonical form of a path to a file that exists on this machine, or
/// `None` when there is no such file.
///
/// Canonical, because the compiler records canonical paths and an editor does
/// not send them: the two differ by symbolic links, and on Windows by the
/// `\\?\` prefix.
///
/// A relative path is never on disk. It would resolve against the debug
/// server's working directory, which has nothing to do with the directory the
/// path was relative to.
fn path_on_disk(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    path.is_absolute().then(|| path.canonicalize().ok())?
}

/// Compares two paths or path components using the host filesystem's case
/// rules.
///
/// Windows and macOS default to case-insensitive filesystems, so `Demo.st`
/// and `demo.st` name the same file there. Linux and other Unixes are
/// case-sensitive, where they are genuinely *different* files — folding case
/// would bind a breakpoint to the wrong source. (The insensitive form folds
/// ASCII only; Windows applies full Unicode case rules, which matters solely
/// for non-ASCII file names that differ only by case.)
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn names_match(recorded: &str, requested: &str) -> bool {
    recorded.eq_ignore_ascii_case(requested)
}

/// See the case-insensitive counterpart for why this is host-conditional.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn names_match(recorded: &str, requested: &str) -> bool {
    recorded == requested
}

/// The components of a path, last one first, treating both `/` and `\` as
/// separators.
///
/// Deliberately string-based rather than [`Path::components`], which splits by
/// the rules of the *host* platform: a `C:\work\demo.st` recorded by a compiler
/// on Windows is a single component on a Unix host.
fn path_components(path: &str) -> impl Iterator<Item = &str> {
    path.rsplit(['/', '\\'])
}

/// The final path component.
fn file_name(path: &str) -> &str {
    path_components(path).next().unwrap_or(path)
}

/// Resolve a paused frame to its POU name and source location.
///
/// The line map lookup returns the entry enclosing `pc` (largest offset
/// `<= pc`). A frame with no FUNC_NAME entry keeps the `function {id}`
/// fallback; one with no line map hit reports the "unknown" line and no
/// source, which clients render as a name-only frame. A `pc` beyond `u16`
/// likewise resolves to unknown — the line map cannot describe an offset it
/// has no room to store.
pub fn resolve_frame(
    debug: Option<&DebugSection>,
    function_id: FunctionId,
    pc: usize,
) -> FrameInfo {
    let name = debug
        .and_then(|d| d.func_names.iter().find(|f| f.function_id == function_id))
        .map(|f| f.name.clone())
        .unwrap_or_else(|| format!("function {}", function_id.raw()));

    let location = u16::try_from(pc)
        .ok()
        .and_then(|offset| debug?.lookup_source_location(function_id, offset))
        .filter(|e| e.source_line.raw() != 0);

    match location {
        Some(entry) => FrameInfo {
            name,
            line: entry.source_line,
            column: entry.source_column,
            source: debug
                .and_then(|d| d.source_files.get(usize::from(entry.file_id.raw())))
                .map(|sf: &SourceFileEntry| (file_name(&sf.path).to_string(), sf.path.clone())),
        },
        None => FrameInfo {
            name,
            line: SourceLine::default(),
            column: SourceColumn::default(),
            source: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_container::debug_section::{FuncNameEntry, LineMapEntry, SourceFileEntry};
    use ironplc_container::{SourceColumn, SourceFileId, SourceLine};

    fn line_entry(function_id: FunctionId, offset: u16, file: u16, line: u16) -> LineMapEntry {
        LineMapEntry {
            function_id,
            bytecode_offset: offset,
            file_id: SourceFileId::new(file),
            source_line: SourceLine::new(line),
            source_column: SourceColumn::new(1),
        }
    }

    fn source_file(path: &str) -> SourceFileEntry {
        SourceFileEntry {
            path: path.into(),
            content_hash: [0u8; ironplc_container::debug_section::SOURCE_FILE_HASH_LEN],
        }
    }

    /// A debug section for one scan function: statements on lines 10 and 12
    /// (offsets 0 and 6) of `demo.st`.
    fn a_debug_section() -> DebugSection {
        DebugSection {
            func_names: vec![FuncNameEntry {
                function_id: FunctionId::SCAN,
                name: "MAIN".into(),
            }],
            line_map: vec![
                line_entry(FunctionId::SCAN, 0, 0, 10),
                line_entry(FunctionId::SCAN, 6, 0, 12),
            ],
            source_files: vec![source_file("demo.st")],
            ..DebugSection::default()
        }
    }

    #[test]
    fn resolve_breakpoint_when_line_has_code_then_binds_exactly() {
        let debug = a_debug_section();
        let resolved = resolve_breakpoint(Some(&debug), "demo.st", SourceLine::new(10)).unwrap();
        assert_eq!(resolved.line.raw(), 10);
        assert_eq!(resolved.locations, vec![(FunctionId::SCAN, 0)]);
    }

    #[test]
    fn resolve_breakpoint_when_line_has_no_code_then_snaps_forward() {
        let debug = a_debug_section();
        let resolved = resolve_breakpoint(Some(&debug), "demo.st", SourceLine::new(11)).unwrap();
        assert_eq!(resolved.line.raw(), 12);
        assert_eq!(resolved.locations, vec![(FunctionId::SCAN, 6)]);
    }

    #[test]
    fn resolve_breakpoint_when_line_past_end_then_none() {
        let debug = a_debug_section();
        assert!(resolve_breakpoint(Some(&debug), "demo.st", SourceLine::new(13)).is_none());
    }

    #[test]
    fn resolve_breakpoint_when_no_debug_or_no_line_map_then_none() {
        assert!(resolve_breakpoint(None, "demo.st", SourceLine::new(10)).is_none());
        let empty = DebugSection::default();
        assert!(resolve_breakpoint(Some(&empty), "demo.st", SourceLine::new(10)).is_none());
    }

    #[test]
    fn resolve_breakpoint_when_path_differs_by_directory_then_matches_by_file_name() {
        let debug = a_debug_section();
        let resolved =
            resolve_breakpoint(Some(&debug), "/work/project/demo.st", SourceLine::new(10)).unwrap();
        assert_eq!(resolved.line.raw(), 10);
        // A Windows-style separator also splits, so a container compiled on
        // Windows still matches when debugged elsewhere.
        assert!(
            resolve_breakpoint(Some(&debug), "C:\\work\\demo.st", SourceLine::new(10)).is_some()
        );
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn resolve_breakpoint_when_case_differs_on_case_insensitive_host_then_matches() {
        let debug = a_debug_section();
        assert!(resolve_breakpoint(Some(&debug), "/work/Demo.st", SourceLine::new(10)).is_some());
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    #[test]
    fn resolve_breakpoint_when_case_differs_on_case_sensitive_host_then_none() {
        // On a case-sensitive filesystem `Demo.st` is a different file from
        // `demo.st`; folding case would bind the breakpoint to the wrong one.
        let debug = a_debug_section();
        assert!(resolve_breakpoint(Some(&debug), "/work/Demo.st", SourceLine::new(10)).is_none());
    }

    #[test]
    fn resolve_breakpoint_when_path_is_different_file_then_none() {
        let debug = a_debug_section();
        assert!(resolve_breakpoint(Some(&debug), "/work/other.st", SourceLine::new(10)).is_none());
    }

    /// Creates `dir/<relative>` and returns its canonical path, which is what
    /// `ironplcc` records for a file it compiles.
    fn a_file_on_disk(dir: &tempfile::TempDir, relative: &str) -> String {
        let path = dir.path().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "").unwrap();
        path.canonicalize().unwrap().to_str().unwrap().to_string()
    }

    /// A debug section for a program built from `paths`. File `N` holds one
    /// statement on line 10, at offset `N`, so the armed offsets say which
    /// files a breakpoint on line 10 bound to.
    fn a_debug_section_built_from(paths: &[&str]) -> DebugSection {
        DebugSection {
            line_map: (0..paths.len() as u16)
                .map(|file| line_entry(FunctionId::SCAN, file, file, 10))
                .collect(),
            source_files: paths.iter().map(|path| source_file(path)).collect(),
            ..DebugSection::default()
        }
    }

    /// The offset a breakpoint on line 10 of `requested` arms, or `None` when
    /// it is unverified.
    fn bound_offset(debug: &DebugSection, requested: &str) -> Option<usize> {
        resolve_breakpoint(Some(debug), requested, SourceLine::new(10))
            .map(|resolved| resolved.locations[0].1)
    }

    #[test]
    fn resolve_breakpoint_when_other_file_on_disk_has_same_name_then_none() {
        let dir = tempfile::tempdir().unwrap();
        let built_from = a_file_on_disk(&dir, "a/main.st");
        let other = a_file_on_disk(&dir, "b/main.st");
        let debug = a_debug_section_built_from(&[&built_from]);

        assert_eq!(bound_offset(&debug, &built_from), Some(0));
        assert_eq!(bound_offset(&debug, &other), None);
    }

    #[cfg(unix)]
    #[test]
    fn resolve_breakpoint_when_path_goes_through_symlink_then_binds() {
        let dir = tempfile::tempdir().unwrap();
        let built_from = a_file_on_disk(&dir, "a/main.st");
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(dir.path().join("a"), &link).unwrap();
        let debug = a_debug_section_built_from(&[&built_from]);

        let requested = link.join("main.st");
        assert_eq!(bound_offset(&debug, requested.to_str().unwrap()), Some(0));
    }

    #[test]
    fn resolve_breakpoint_when_recorded_path_not_on_disk_then_matches_by_file_name() {
        let dir = tempfile::tempdir().unwrap();
        let requested = a_file_on_disk(&dir, "checkout/main.st");
        // The recorded directory was here, but the file is not any more.
        let missing = dir.path().canonicalize().unwrap().join("ci/main.st");

        for recorded in [missing.to_str().unwrap(), "/ci/main.st", "C:\\ci\\main.st"] {
            let debug = a_debug_section_built_from(&[recorded]);
            assert_eq!(bound_offset(&debug, &requested), Some(0), "{recorded}");
        }
    }

    #[test]
    fn resolve_breakpoint_when_requested_path_not_on_disk_then_matches_by_file_name() {
        // The editor runs on another machine than the debug server.
        let dir = tempfile::tempdir().unwrap();
        let built_from = a_file_on_disk(&dir, "a/main.st");
        let debug = a_debug_section_built_from(&[&built_from]);

        assert_eq!(bound_offset(&debug, "C:\\work\\main.st"), Some(0));
    }

    #[test]
    fn resolve_breakpoint_when_recorded_path_relative_then_working_directory_ignored() {
        // Tests run in the crate directory, so `Cargo.toml` also resolves
        // there. That is not the file the container was built from.
        assert!(Path::new("Cargo.toml").exists());
        let dir = tempfile::tempdir().unwrap();
        let requested = a_file_on_disk(&dir, "Cargo.toml");
        let debug = a_debug_section_built_from(&["Cargo.toml"]);

        assert_eq!(bound_offset(&debug, &requested), Some(0));
    }

    #[test]
    fn resolve_breakpoint_when_built_from_two_files_with_same_name_then_binds_only_requested() {
        let dir = tempfile::tempdir().unwrap();
        let a = a_file_on_disk(&dir, "a/main.st");
        let b = a_file_on_disk(&dir, "b/main.st");
        let debug = a_debug_section_built_from(&[&a, &b]);

        assert_eq!(bound_offset(&debug, &a), Some(0));
        assert_eq!(bound_offset(&debug, &b), Some(1));
    }

    #[test]
    fn resolve_breakpoint_when_built_elsewhere_from_same_names_then_longest_shared_tail_binds() {
        let debug = a_debug_section_built_from(&["C:\\ci\\a\\main.st", "C:\\ci\\b\\main.st"]);

        assert_eq!(bound_offset(&debug, "/work/a/main.st"), Some(0));
        assert_eq!(bound_offset(&debug, "/work/b/main.st"), Some(1));
    }

    #[test]
    fn resolve_breakpoint_when_built_elsewhere_and_equal_shared_tail_then_binds_all() {
        // One statement in each file, in a function of its own.
        let mut debug = a_debug_section_built_from(&["/ci/a/main.st", "/ci/b/main.st"]);
        debug.line_map[1].function_id = FunctionId::INIT;

        let resolved =
            resolve_breakpoint(Some(&debug), "/work/c/main.st", SourceLine::new(10)).unwrap();
        assert_eq!(
            resolved.locations,
            vec![(FunctionId::SCAN, 0), (FunctionId::INIT, 1)]
        );
    }

    #[test]
    fn resolve_breakpoint_when_no_source_file_table_then_path_is_not_checked() {
        let mut debug = a_debug_section();
        debug.source_files.clear();
        let resolved =
            resolve_breakpoint(Some(&debug), "anything.st", SourceLine::new(10)).unwrap();
        assert_eq!(resolved.line.raw(), 10);
    }

    #[test]
    fn resolve_breakpoint_when_multiple_offsets_on_line_then_arms_statement_start() {
        let mut debug = a_debug_section();
        // A second, later offset on line 10: the earlier one is the start.
        debug.line_map.push(line_entry(FunctionId::SCAN, 3, 0, 10));
        let resolved = resolve_breakpoint(Some(&debug), "demo.st", SourceLine::new(10)).unwrap();
        assert_eq!(resolved.locations, vec![(FunctionId::SCAN, 0)]);
    }

    #[test]
    fn resolve_breakpoint_when_two_functions_on_line_then_arms_both() {
        let mut debug = a_debug_section();
        debug.line_map.push(line_entry(FunctionId::INIT, 4, 0, 10));
        let resolved = resolve_breakpoint(Some(&debug), "demo.st", SourceLine::new(10)).unwrap();
        assert_eq!(resolved.locations.len(), 2);
        assert!(resolved.locations.contains(&(FunctionId::SCAN, 0)));
        assert!(resolved.locations.contains(&(FunctionId::INIT, 4)));
    }

    #[test]
    fn resolve_frame_when_named_and_mapped_then_full_frame_info() {
        let debug = a_debug_section();
        // pc 7 is inside the statement starting at offset 6 (line 12).
        let info = resolve_frame(Some(&debug), FunctionId::SCAN, 7);
        assert_eq!(info.name, "MAIN");
        assert_eq!(info.line.raw(), 12);
        assert_eq!(info.column.raw(), 1);
        assert_eq!(info.source, Some(("demo.st".into(), "demo.st".into())));
    }

    #[test]
    fn resolve_frame_when_unnamed_function_then_id_fallback() {
        let debug = a_debug_section();
        let info = resolve_frame(Some(&debug), FunctionId::new(7), 0);
        assert_eq!(info.name, "function 7");
        assert_eq!(info.line.raw(), 0);
        assert!(info.source.is_none());
    }

    #[test]
    fn resolve_frame_when_no_debug_section_then_fallback_frame() {
        let info = resolve_frame(None, FunctionId::SCAN, 3);
        assert_eq!(info.name, "function 1");
        assert_eq!(info.line.raw(), 0);
        assert_eq!(info.column.raw(), 0);
        assert!(info.source.is_none());
    }
}
