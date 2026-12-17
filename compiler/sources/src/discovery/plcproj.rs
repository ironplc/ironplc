//! `.plcproj` discovery, parsing, and merging.
//!
//! A `.plcproj` is the actual compilation-unit manifest: it lists the
//! source files (`<Compile Include="...">`) and compatibility-library
//! references (`<PlaceholderReference>`/`<LibraryReference>`) that make
//! up one TwinCAT PLC project. `super::sln` resolves *which* `.plcproj`
//! files belong to a solution; this module does the actual XML parsing
//! and, when a solution has more than one `.plcproj`, merges them into a
//! single compilation unit.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use super::declared_path::{ambiguous_reason, resolve_declared_path, DeclaredPath};
use super::{DiscoveredProject, NamedProject, ProjectType};
use crate::libraries::{LibraryName, LibraryReference};
use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_problems::Problem;

/// Bundled libraries TwinCAT provides to every PLC project without a
/// reference anywhere in the `.plcproj` — the built-in (compiler-operator)
/// surface. Discovering a TwinCAT project always activates these
/// (`REQ-CL-sources-008`); there is no way to opt out, because there is no
/// TwinCAT project without them.
///
/// Deliberately a hard-coded list for now: a manifest-driven "implicit"
/// marker would need to express *which vendor's* project format implies the
/// library, and that mechanism does not exist yet. When a second vendor
/// project discovery arrives, replace this with the real mechanism.
const TWINCAT_IMPLICIT_LIBRARIES: &[&str] = &["Tc2_BuiltIns"];

/// Parse and merge a resolved, non-empty list of `.plcproj` paths into
/// one compilation unit.
///
/// A real solution commonly has more than one `.plcproj` -- a main PLC
/// project plus one or more library/shared sub-projects that it (or
/// each other) reference types from. All given `.plcproj` files are
/// merged into a single compilation unit, the same principle already
/// applied to LSP workspace folders.
pub(super) fn merge_plcproj_projects(
    dir: &Path,
    plcproj_paths: Vec<PathBuf>,
) -> Result<DiscoveredProject, Diagnostic> {
    // <Compile Include="..."> paths in a .plcproj are always relative to
    // that .plcproj file's own directory, not the (possibly higher, now
    // that files can be nested arbitrarily deep) directory originally
    // passed to discover() -- each is parsed against its own directory
    // regardless of how many sub-projects are being merged.
    let single = plcproj_paths.len() == 1;
    let mut merged_files = Vec::new();
    let mut merged_errors = Vec::new();
    let mut merged_library_references: Vec<LibraryReference> = Vec::new();
    let mut merged_projects: Vec<NamedProject> = Vec::new();
    let mut seen_files = HashSet::new();
    let mut seen_libraries: HashSet<LibraryName> = HashSet::new();
    let mut merged_root_dir = dir.to_path_buf();

    for plcproj_path in &plcproj_paths {
        let plcproj_dir = plcproj_path.parent().unwrap_or(dir);
        let project = parse_plcproj(plcproj_path, plcproj_dir)?;

        if single {
            merged_root_dir = project.root_dir.clone();
        }

        // A library referenced by more than one sub-project must only be
        // activated once. Dedup by name (first reference wins), matching the
        // name-only resolution the registry performs downstream.
        for reference in project.library_references {
            if seen_libraries.insert(reference.name.clone()) {
                merged_library_references.push(reference);
            }
        }

        let mut contributed = Vec::new();
        for file in project.files {
            // A file referenced by more than one sub-project (a shared
            // dependency) must only be loaded/declared once. Dedup by
            // canonical path, not the raw resolved path -- two
            // sub-projects in different directories that both reach the
            // same file via a relative `..` segment resolve to distinct,
            // non-canonicalized paths that still name the same file.
            let key = fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
            if seen_files.insert(key) {
                merged_files.push(file.clone());
                contributed.push(file);
            }
        }
        // A file is the first project's that lists it, as it is loaded once.
        for named in project.projects {
            merged_projects.push(NamedProject {
                name: named.name,
                manifest: named.manifest,
                files: contributed.clone(),
            });
        }
        merged_errors.extend(project.errors);
    }

    // Implicit (vendor built-in) libraries: TwinCAT provides these names to
    // every project with no reference anywhere in the .plcproj, so discovering
    // a TwinCAT project activates them (`REQ-CL-sources-008`). The synthetic
    // reference joins the merged list before downstream resolution and is
    // deduped against any real reference of the same name.
    append_implicit_references(
        &mut merged_library_references,
        &mut seen_libraries,
        &plcproj_paths[0],
    );

    Ok(DiscoveredProject {
        project_type: ProjectType::TwinCat,
        root_dir: merged_root_dir,
        files: merged_files,
        library_references: merged_library_references,
        projects: merged_projects,
        errors: merged_errors,
    })
}

/// Append a synthetic reference for every library in
/// [`TWINCAT_IMPLICIT_LIBRARIES`] the project does not already reference
/// (`REQ-CL-sources-008`).
///
/// TwinCAT provides implicit libraries to every project, so the discovered
/// project file itself is the activation signal; `declared_in` anchors any
/// downstream diagnostic on that project file. A reference the project file
/// makes to an implicit library is marked implicit as well, so ignoring
/// references never deactivates one.
fn append_implicit_references(
    references: &mut Vec<LibraryReference>,
    seen: &mut HashSet<LibraryName>,
    declared_in: &Path,
) {
    for name in TWINCAT_IMPLICIT_LIBRARIES {
        let name = LibraryName::from(*name);
        // A project may also name an implicit library; that reference
        // activates it whether or not it is there, so it is implicit too.
        for existing in references.iter_mut().filter(|r| r.name == name) {
            existing.implicit = true;
        }
        if seen.insert(name.clone()) {
            references.push(LibraryReference {
                name,
                version: None,
                namespace: None,
                declared_in: FileId::from_path(declared_in),
                implicit: true,
            });
        }
    }
}

/// Parse a `.plcproj` file and extract `<Compile Include="...">` paths.
fn parse_plcproj(plcproj_path: &Path, root_dir: &Path) -> Result<DiscoveredProject, Diagnostic> {
    let content = fs::read_to_string(plcproj_path).map_err(|e| {
        Diagnostic::problem(
            Problem::CannotReadFile,
            Label::file(
                FileId::from_path(plcproj_path),
                format!("Cannot read .plcproj file: {e}"),
            ),
        )
    })?;

    let doc = roxmltree::Document::parse(&content).map_err(|e| {
        Diagnostic::problem(
            Problem::XmlMalformed,
            Label::file(
                FileId::from_path(plcproj_path),
                format!("Malformed .plcproj XML: {e}"),
            ),
        )
    })?;

    let mut files = Vec::new();
    let mut errors = Vec::new();
    let library_references = parse_library_references(&doc, plcproj_path);

    // Find all <Compile Include="..."> elements anywhere in the document.
    // An entry that doesn't resolve to a real file (a stale reference, a
    // genuinely missing asset, a name that matches more than one file
    // ignoring case) is recorded as an error and skipped -- but does not
    // abort the whole project: every other per-file problem in the
    // codebase already works this way, and one bad reference shouldn't
    // hide every other, perfectly valid file in the same project from
    // ever being checked. The command as a whole must still fail, though
    // (see `errors` field doc).
    for node in doc.descendants() {
        if node.is_element() && node.tag_name().name() == "Compile" {
            if let Some(include) = node.attribute("Include") {
                // Resolve relative to the .plcproj directory, ignoring case
                // the way TwinCAT's filesystem does (`REQ-TPD-sources-004`).
                let resolved = match resolve_declared_path(root_dir, include) {
                    DeclaredPath::Found(path) if path.is_file() => path,
                    DeclaredPath::Found(path) | DeclaredPath::Missing(path) => {
                        errors.push(unreadable_entry(
                            plcproj_path,
                            format!(
                                "Referenced file does not exist: {} (resolved to {})",
                                include,
                                path.display()
                            ),
                        ));
                        continue;
                    }
                    DeclaredPath::Ambiguous(candidates) => {
                        errors.push(unreadable_entry(
                            plcproj_path,
                            format!(
                                "Referenced file is ambiguous: {}",
                                ambiguous_reason(include, &candidates)
                            ),
                        ));
                        continue;
                    }
                };

                files.push(resolved);
            }
        }
    }

    Ok(DiscoveredProject {
        project_type: ProjectType::TwinCat,
        root_dir: root_dir.to_path_buf(),
        projects: vec![NamedProject {
            name: project_name(&doc, plcproj_path),
            manifest: plcproj_path.to_path_buf(),
            files: files.clone(),
        }],
        files,
        library_references,
        errors,
    })
}

/// A `<Compile Include>` entry that does not resolve to one readable
/// file, reported against the `.plcproj` that declares it.
fn unreadable_entry(plcproj_path: &Path, message: String) -> Diagnostic {
    Diagnostic::problem(
        Problem::CannotReadFile,
        Label::file(FileId::from_path(plcproj_path), message),
    )
}

/// The name a `.plcproj` goes by: its `<Name>` element, else the file stem.
///
/// This is the name another project's `<PlaceholderReference Include="...">`
/// uses to refer to it.
fn project_name(doc: &roxmltree::Document, plcproj_path: &Path) -> String {
    doc.descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "Name")
        .and_then(|node| node.text())
        .map(|text| text.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            plcproj_path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

/// Extract the compatibility-library references from a parsed `.plcproj`.
///
/// A `.plcproj` states which libraries the project uses (the vendor's own
/// record) in `<ItemGroup>` as one of two element types (`REQ-CL-sources-001`):
///
/// - `<PlaceholderReference Include="Name">` — the common, version-flexible
///   form. The version lives in `<DefaultResolution>Name, Version (Vendor)`,
///   usually the `*` wildcard.
/// - `<LibraryReference Include="Name,Version,Vendor">` — a concrete, pinned
///   reference.
///
/// Both may carry a `<Namespace>` child (the qualifier the source may write).
/// A reference marked `<SystemLibrary>true</SystemLibrary>` (CODESYS /
/// visualization system libraries such as `VisuElems`) is not vendor-authored
/// ST we bundle, so the first increment skips it. Element names are matched by
/// local name, so the MSBuild default `xmlns` does not need special handling —
/// the same way `<Compile>` is already read.
fn parse_library_references(
    doc: &roxmltree::Document,
    plcproj_path: &Path,
) -> Vec<LibraryReference> {
    let declared_in = FileId::from_path(plcproj_path);
    let mut references = Vec::new();

    for node in doc.descendants() {
        if !node.is_element() {
            continue;
        }

        let (raw_name, version) = match node.tag_name().name() {
            "PlaceholderReference" => {
                let Some(include) = node.attribute("Include") else {
                    continue;
                };
                // The version, when present, is the middle field of
                // `<DefaultResolution>Name, Version (Vendor)</DefaultResolution>`.
                let version = child_text(node, "DefaultResolution")
                    .and_then(|resolution| default_resolution_version(&resolution));
                (include.to_string(), version)
            }
            "LibraryReference" => {
                let Some(include) = node.attribute("Include") else {
                    continue;
                };
                // Include is `Name,Version,Vendor`.
                let mut fields = include.splitn(3, ',');
                let name = fields.next().unwrap_or("").trim().to_string();
                let version = fields
                    .next()
                    .map(|field| field.trim().to_string())
                    .filter(|field| !field.is_empty());
                (name, version)
            }
            _ => continue,
        };

        // Skip system libraries for now (REQ-CL-sources-001 note).
        if child_text(node, "SystemLibrary")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
        {
            continue;
        }

        let name = raw_name.trim();
        if name.is_empty() {
            continue;
        }

        let namespace = child_text(node, "Namespace")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());

        references.push(LibraryReference {
            name: LibraryName::from(name),
            version,
            namespace,
            declared_in: declared_in.clone(),
            implicit: false,
        });
    }

    references
}

/// The trimmed text of the first direct child element named `tag`, if any.
fn child_text(node: roxmltree::Node, tag: &str) -> Option<String> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == tag)
        .and_then(|child| child.text())
        .map(str::to_string)
}

/// Extract the version from a `<DefaultResolution>` value of the form
/// `Name, Version (Vendor)`. Returns `None` when no version is present.
fn default_resolution_version(resolution: &str) -> Option<String> {
    let after_name = resolution.split_once(',')?.1;
    let version = after_name.split('(').next()?.trim();
    if version.is_empty() {
        None
    } else {
        Some(version.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::super::discover;
    use super::super::fixtures::{in_tree, tree, tree_file};
    use super::*;

    // Every case points at a checked-in tree under
    // `resources/test/discovery`; see `fixtures.rs`.

    #[test]
    fn append_implicit_references_when_already_seen_then_appends_nothing() {
        let mut references = Vec::new();
        let mut seen: HashSet<LibraryName> = TWINCAT_IMPLICIT_LIBRARIES
            .iter()
            .map(|name| LibraryName::from(*name))
            .collect();

        append_implicit_references(&mut references, &mut seen, Path::new("project.plcproj"));

        assert!(references.is_empty());
    }

    // -- <Compile> entries --

    #[test]
    fn discover_when_plcproj_with_subdirectory_paths_then_resolves() {
        let result = discover(&tree("plcproj_subdirectory_paths")).unwrap();

        assert_eq!(result.project_type, ProjectType::TwinCat);
        assert_eq!(result.files.len(), 1);
        assert!(result.files[0].ends_with("POUs/MAIN.TcPOU"));
    }

    #[test]
    fn discover_when_plcproj_references_missing_file_then_returns_error_but_keeps_discovering() {
        // A single unresolvable <Compile> entry must not abort discovery
        // for the whole project -- it's recorded as an error and
        // skipped, matching how every other per-file problem in the
        // codebase is handled. It must still be surfaced as an error,
        // though (not downgraded to a mere warning): the caller is
        // responsible for still failing the overall command.
        let result = discover(&tree("plcproj_missing_entry")).unwrap();

        assert_eq!(result.project_type, ProjectType::TwinCat);
        assert!(result.files.is_empty());
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].primary.message.contains("MISSING.TcPOU"));
    }

    #[test]
    fn discover_when_plcproj_has_valid_and_missing_entries_then_valid_file_still_resolves() {
        let result = discover(&tree("plcproj_valid_and_missing_entries")).unwrap();

        assert_eq!(result.files.len(), 1);
        assert!(result.files[0].ends_with("A.TcPOU"));
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].primary.message.contains("MISSING.TcPOU"));
    }

    #[test]
    fn discover_when_all_plcproj_entries_unresolvable_then_returns_empty_with_errors() {
        // Not a special case -- matches the existing "no <Compile>
        // entries at all" precedent (empty files list, no `Err`), but
        // still reports one error per unresolvable entry.
        let result = discover(&tree("plcproj_all_entries_missing")).unwrap();

        assert!(result.files.is_empty());
        assert_eq!(result.errors.len(), 2);
    }

    #[test]
    fn discover_when_plcproj_with_no_compile_entries_then_returns_empty_twincat() {
        let result = discover(&tree("plcproj_no_compile_entries")).unwrap();

        assert_eq!(result.project_type, ProjectType::TwinCat);
        assert!(result.files.is_empty());
    }

    #[test]
    fn discover_when_plcproj_with_multiple_files_then_preserves_order() {
        let result = discover(&tree("plcproj_multiple_files")).unwrap();

        assert_eq!(result.project_type, ProjectType::TwinCat);
        assert_eq!(result.files.len(), 3);
        // Order matches .plcproj declaration order, not alphabetical.
        assert!(result.files[0].ends_with("B_Second.TcPOU"));
        assert!(result.files[1].ends_with("A_First.TcPOU"));
        assert!(result.files[2].ends_with("C_Third.TcDUT"));
    }

    #[test]
    fn discover_when_plcproj_with_malformed_xml_then_returns_diagnostic() {
        let error = discover(&tree("plcproj_malformed")).unwrap_err();

        assert_eq!(error.code, "P0006"); // XmlMalformed
    }

    // -- Library references --

    #[test]
    fn discover_when_plcproj_has_no_references_then_implicit_libraries_added() {
        let result = discover(&tree("plcproj_only")).unwrap();

        let names: Vec<&str> = result
            .library_references
            .iter()
            .map(|reference| reference.name.as_str())
            .collect();
        assert_eq!(names, ["Tc2_BuiltIns"]);
    }

    #[test]
    fn discover_when_plcproj_already_references_implicit_library_then_not_duplicated() {
        let result = discover(&tree("plcproj_implicit_library_declared")).unwrap();

        let count = result
            .library_references
            .iter()
            .filter(|reference| reference.name.as_str() == "Tc2_BuiltIns")
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn discover_when_plcproj_already_references_implicit_library_then_marked_implicit() {
        let result = discover(&tree("plcproj_implicit_library_declared")).unwrap();

        let reference = result
            .library_references
            .iter()
            .find(|reference| reference.name.as_str() == "Tc2_BuiltIns")
            .unwrap();
        assert!(reference.implicit);
    }

    #[test]
    fn discover_when_plcproj_has_library_references_then_reads_them() {
        let result = discover(&tree("plcproj_library_references")).unwrap();

        // The two declared references in declaration order, then the
        // implicit Tc2_BuiltIns every TwinCAT project gets.
        let references = &result.library_references;
        assert_eq!(references.len(), 3);
        assert_eq!(references[0].name.as_str(), "Tc2_System");
        assert_eq!(references[0].version.as_deref(), Some("*"));
        assert_eq!(references[0].namespace.as_deref(), Some("Tc2_System"));
        assert_eq!(references[1].name.as_str(), "Tc2_Utilities");
        assert_eq!(references[1].version.as_deref(), Some("3.3.7.0"));
        assert_eq!(references[2].name.as_str(), "Tc2_BuiltIns");
        assert_eq!(references[2].version, None);
    }

    #[test]
    fn discover_when_plcproj_has_no_name_element_then_project_name_is_file_stem() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("Lib.plcproj"),
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003"></Project>"#,
        )
        .unwrap();
        let result = discover(dir.path()).unwrap();
        assert_eq!(project_names(&result), ["Lib"]);
    }

    #[test]
    fn discover_when_plcproj_has_name_element_then_project_name_is_it() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(
            dir.path().join("file.plcproj"),
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <PropertyGroup><Name>BROTLib</Name></PropertyGroup>
</Project>"#,
        )
        .unwrap();
        let result = discover(dir.path()).unwrap();
        assert_eq!(project_names(&result), ["BROTLib"]);
    }

    #[test]
    fn discover_when_plcproj_reference_is_system_library_then_skipped() {
        let result = discover(&tree("plcproj_system_library")).unwrap();

        // The system library is skipped; only the implicit Tc2_BuiltIns
        // every TwinCAT project gets remains.
        let names: Vec<&str> = result
            .library_references
            .iter()
            .map(|reference| reference.name.as_str())
            .collect();
        assert_eq!(names, ["Tc2_BuiltIns"]);
    }

    #[test]
    fn discover_when_multiple_plcproj_reference_same_library_then_deduplicated() {
        let result = discover(&tree("two_plcproj_same_library")).unwrap();

        // The shared reference is deduplicated to one entry, followed by
        // the implicit Tc2_BuiltIns.
        let names: Vec<&str> = result
            .library_references
            .iter()
            .map(|reference| reference.name.as_str())
            .collect();
        assert_eq!(names, ["Tc2_System", "Tc2_BuiltIns"]);
    }

    // -- Merging sub-projects --

    #[test]
    fn discover_when_tsproj_names_plcproj_in_different_directories_then_merges_all() {
        // A solution with a main PLC project and a separate library
        // sub-project -- both must be loaded together so a type declared
        // in one is visible when referenced from the other.
        let result = discover(&tree("two_plcproj_directories")).unwrap();

        assert_eq!(result.project_type, ProjectType::TwinCat);
        assert_eq!(result.files.len(), 2);
        assert!(result.files.iter().any(|f| f.ends_with("MAIN.TcPOU")));
        assert!(result.files.iter().any(|f| f.ends_with("FB_Shared.TcPOU")));
    }

    #[test]
    fn discover_when_multiple_plcproj_merged_then_root_dir_is_manifest_directory() {
        let result = discover(&tree("two_plcproj_directories")).unwrap();

        // With more than one sub-project merged, there is no single
        // meaningful ".plcproj directory" to fall back on -- unlike the
        // single-.plcproj case, root_dir is the directory holding the
        // manifest that named them.
        assert_eq!(result.root_dir, tree("two_plcproj_directories"));
    }

    #[test]
    fn discover_when_single_plcproj_named_by_manifest_then_root_dir_is_plcproj_directory() {
        let result = discover(&tree("sln_chain")).unwrap();

        // root_dir must be where the .plcproj actually lives, not the
        // directory holding the manifest that named it -- otherwise a
        // .plcproj referencing a file in a further subdirectory of its
        // own would resolve against the wrong base.
        assert_eq!(result.root_dir, tree_file("sln_chain", "Runtime"));
    }

    #[test]
    fn discover_when_plcproj_references_file_in_its_own_subdirectory_then_resolves() {
        // sln_chain's .plcproj names POUs\LIVE.TcPOU, two levels below
        // the folder that was opened.
        let result = discover(&tree("sln_chain")).unwrap();

        assert_eq!(result.files.len(), 1);
        assert!(result.files[0].ends_with("Runtime/POUs/LIVE.TcPOU"));
        assert!(in_tree(&result.files[0], "sln_chain"));
    }

    #[test]
    fn discover_when_same_file_referenced_by_two_plcproj_then_deduplicated() {
        // Two sub-projects that both reference the same physical file
        // (a shared dependency living in a common directory, reached via
        // `..`) must only load and declare it once.
        let result = discover(&tree("shared_file_two_plcproj")).unwrap();

        let matches: Vec<_> = result
            .files
            .iter()
            .filter(|f| f.ends_with("GVL_Shared.TcGVL"))
            .collect();
        assert_eq!(matches.len(), 1);
    }

    #[test]
    fn discover_when_same_file_referenced_by_two_plcproj_then_file_is_first_projects() {
        let result = discover(&tree("shared_file_two_plcproj")).unwrap();

        let projects: Vec<(&str, usize)> = result
            .projects
            .iter()
            .map(|project| (project.name.as_str(), project.files.len()))
            .collect();
        assert_eq!(projects, [("ProjectA", 1), ("ProjectB", 0)]);
        assert!(result.projects[0].files[0].ends_with("GVL_Shared.TcGVL"));
    }

    #[test]
    fn discover_when_two_plcproj_then_each_project_lists_its_files() {
        let result = discover(&tree("two_plcproj_directories")).unwrap();

        let mut listed: Vec<PathBuf> = result
            .projects
            .iter()
            .flat_map(|project| project.files.iter().cloned())
            .collect();
        listed.sort();
        let mut files = result.files.clone();
        files.sort();
        assert_eq!(result.projects.len(), 2);
        assert_eq!(listed, files);
    }

    /// The names of the projects `result` found, in order.
    fn project_names(result: &DiscoveredProject) -> Vec<&str> {
        result
            .projects
            .iter()
            .map(|project| project.name.as_str())
            .collect()
    }
}
