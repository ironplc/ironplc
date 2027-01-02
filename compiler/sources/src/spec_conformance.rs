//! Spec conformance tests for sources-owned requirements: the
//! compatibility-library package format and loader/activation set, and
//! TwinCAT project discovery.
//!
//! Each test is annotated with `#[spec_test(REQ_CL_sources_NNN)]`,
//! `#[spec_test(REQ_LF_sources_NNN)]` or `#[spec_test(REQ_TPD_sources_NNN)]`,
//! which adds `#[test]` and references a
//! build-script-generated constant so the test fails to compile if the
//! requirement is removed from the spec. The `all_spec_requirements_have_tests`
//! meta-test asserts every sources-owned requirement has a test here.
//!
//! Requirements whose implementation lands in a later phase are wired with
//! `#[ignore]` so the meta-test still passes.
//!
//! See `specs/design/compatibility-libraries.md`,
//! `specs/design/compatibility-library-format.md`,
//! `specs/design/ignored-library-references.md` and
//! `specs/design/twincat-project-discovery.md`.

use std::fs;

use ironplc_dsl::common::{Library, LibraryElementKind};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::Profile;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;
use tempfile::TempDir;

use crate::discovery::{
    discover, is_case_sensitive, select_profile, ProfileSource, SelectedProfile,
};
use crate::libraries::manifest::LibraryManifest;
use crate::libraries::{LibraryName, LibraryReference, LibraryRegistry};
use crate::SourceProject;

#[test]
fn all_spec_requirements_have_tests() {
    assert!(
        crate::spec_requirements::UNTESTED.is_empty(),
        "Requirements in spec with no conformance test: {:?}",
        crate::spec_requirements::UNTESTED
    );
}

/// True when `library` declares a global constant named `PI`.
fn declares_pi(library: &Library) -> bool {
    library.elements.iter().any(|element| {
        matches!(element, LibraryElementKind::GlobalVarDeclarations(globals)
            if globals.iter().any(|v| v.identifier.symbolic_id().is_some_and(|id| id.original() == "PI")))
    })
}

/// Write a minimal, valid `Tc2_System`-style library package under `root`.
fn write_library_package(root: &std::path::Path, name: &str, body: &str) {
    let version_dir = root.join(name).join("1.0.0");
    fs::create_dir_all(&version_dir).unwrap();
    fs::write(
        root.join(name).join("library.toml"),
        format!(
            "name = \"{name}\"\nvendor = \"ACME\"\ndefault_version = \"1.0.0\"\nreferences = [\"https://example.com\"]\n"
        ),
    )
    .unwrap();
    fs::write(version_dir.join(format!("{name}.st")), body).unwrap();
}

// ---------------------------------------------------------------------------
// On-disk format (REQ-LF-sources-*)
// ---------------------------------------------------------------------------

/// REQ-LF-sources-001: A compatibility library is a directory named for the
/// library, containing a `library.toml` manifest and one subdirectory per
/// version, each holding that version's `.st` declaration files.
#[spec_test(REQ_LF_sources_001)]
fn sources_spec_req_lf_001_package_layout_is_read() {
    let dir = TempDir::new().unwrap();
    write_library_package(
        dir.path(),
        "Fixture",
        "VAR_GLOBAL CONSTANT PI : LREAL := 3.14; END_VAR",
    );

    let registry = LibraryRegistry::with_root(dir.path());
    let loaded = registry.load(&LibraryName::from("Fixture")).unwrap();
    // The declaration in the version subdirectory's `.st` file was read.
    assert!(declares_pi(&loaded.library));
}

/// REQ-LF-sources-002: The manifest declares the library's identity — `name`,
/// `vendor`, `default_version` — and the loader rejects a manifest missing any
/// required field.
#[spec_test(REQ_LF_sources_002)]
fn sources_spec_req_lf_002_manifest_declares_identity() {
    let file_id = FileId::from_string("library.toml");
    let manifest = LibraryManifest::from_toml(
        "name = \"Tc2_System\"\nvendor = \"Beckhoff Automation GmbH\"\ndefault_version = \"1.0.0\"\nreferences = [\"https://example.com\"]\n",
        &file_id,
    )
    .unwrap();
    assert_eq!(manifest.name, "Tc2_System");
    assert_eq!(manifest.vendor, "Beckhoff Automation GmbH");
    assert_eq!(manifest.default_version, "1.0.0");

    // Missing `default_version` is rejected.
    let err = LibraryManifest::from_toml(
        "name = \"Tc2_System\"\nvendor = \"Beckhoff Automation GmbH\"\nreferences = [\"https://example.com\"]\n",
        &file_id,
    )
    .unwrap_err();
    assert_eq!(err.code, Problem::LibraryManifestInvalid.code());
}

/// REQ-LF-sources-004: The manifest records the public references the library
/// was authored from (a non-empty `references` list).
#[spec_test(REQ_LF_sources_004)]
fn sources_spec_req_lf_004_manifest_records_references() {
    let file_id = FileId::from_string("library.toml");
    let manifest = LibraryManifest::from_toml(
        "name = \"Tc2_System\"\nvendor = \"ACME\"\ndefault_version = \"1.0.0\"\nreferences = [\"https://example.com/a\", \"https://example.com/b\"]\n",
        &file_id,
    )
    .unwrap();
    assert_eq!(manifest.references.len(), 2);

    // An empty `references` list is rejected.
    let err = LibraryManifest::from_toml(
        "name = \"Tc2_System\"\nvendor = \"ACME\"\ndefault_version = \"1.0.0\"\nreferences = []\n",
        &file_id,
    )
    .unwrap_err();
    assert_eq!(err.code, Problem::LibraryManifestInvalid.code());
}

/// REQ-LF-sources-009: The manifest may list the libraries the library itself
/// references, each with its name and an optional namespace.
#[spec_test(REQ_LF_sources_009)]
fn sources_spec_req_lf_009_manifest_lists_library_references() {
    let dir = TempDir::new().unwrap();
    write_library_package(
        dir.path(),
        "SysFile",
        "TYPE ACCESS_MODE : (AM_READ); END_TYPE",
    );
    let manifest = dir.path().join("SysFile").join("library.toml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str(
        "\n[[library_references]]\nname = \"SysTypes2 Interfaces\"\nnamespace = \"SysTypes\"\n",
    );
    fs::write(&manifest, text).unwrap();

    let registry = LibraryRegistry::with_root(dir.path());
    let loaded = registry.load(&LibraryName::from("SysFile")).unwrap();
    let references = &loaded.manifest.library_references;
    assert_eq!(references.len(), 1);
    assert_eq!(references[0].name, "SysTypes2 Interfaces");
    assert_eq!(references[0].namespace.as_deref(), Some("SysTypes"));

    // A library that lists none references none.
    write_library_package(dir.path(), "Plain", "TYPE T : INT; END_TYPE");
    let plain = registry.load(&LibraryName::from("Plain")).unwrap();
    assert!(plain.manifest.library_references.is_empty());
}

// ---------------------------------------------------------------------------
// Loader / activation behavior (REQ-CL-sources-*)
// ---------------------------------------------------------------------------

/// REQ-CL-sources-002: A library's manifest declares its identity — `name`,
/// `vendor`, `default_version` — and the loader rejects a manifest missing any
/// required field.
#[spec_test(REQ_CL_sources_002)]
fn sources_spec_req_cl_002_loader_validates_manifest_identity() {
    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("Bad");
    fs::create_dir_all(lib_dir.join("1.0.0")).unwrap();
    // Manifest missing `default_version` and `references`.
    fs::write(
        lib_dir.join("library.toml"),
        "name = \"Bad\"\nvendor = \"ACME\"\n",
    )
    .unwrap();

    let registry = LibraryRegistry::with_root(dir.path());
    let err = registry.load(&LibraryName::from("Bad")).unwrap_err();
    assert_eq!(err.code, Problem::LibraryManifestInvalid.code());
}

/// REQ-CL-sources-005: The active library set derives only from explicit
/// activation; the compiler never infers a library from POU source content.
#[spec_test(REQ_CL_sources_005)]
fn sources_spec_req_cl_005_active_set_not_inferred_from_source() {
    let mut project = SourceProject::new();
    // Source that *uses* PI must not auto-activate any library.
    project.add_source(
        FileId::from_string("main.st"),
        "FUNCTION_BLOCK FB VAR x : LREAL := PI; END_VAR END_FUNCTION_BLOCK".to_string(),
    );

    assert!(
        project.activated_libraries().is_empty(),
        "no library may be inferred from source content"
    );
    let (libraries, diagnostics) = project.load_activated_libraries();
    assert!(libraries.is_empty());
    assert!(diagnostics.is_empty());
}

/// REQ-CL-sources-006: An explicit activation request (e.g. the `--library
/// <name>` CLI option) activates the named bundled library for source that has
/// no project context.
#[spec_test(REQ_CL_sources_006)]
fn sources_spec_req_cl_006_explicit_activation_activates_library() {
    let mut project = SourceProject::new();
    project.set_activated_libraries(vec![LibraryName::from("Tc2_System")]);
    assert_eq!(
        project.activated_libraries(),
        [LibraryName::from("Tc2_System")]
    );

    let (libraries, diagnostics) = project.load_activated_libraries();
    assert!(
        diagnostics.is_empty(),
        "unexpected diagnostics: {diagnostics:?}"
    );
    assert_eq!(libraries.len(), 1);
    assert!(
        declares_pi(&libraries[0].library),
        "activated Tc2_System must provide the global constant PI"
    );
}

// ---------------------------------------------------------------------------
// Deferred to later phases (wired now so the meta-test passes).
// ---------------------------------------------------------------------------

/// REQ-CL-sources-001: The compiler reads the set of referenced libraries from
/// a discovered `.plcproj` project file's declared library references and
/// activates the matching bundled libraries.
#[spec_test(REQ_CL_sources_001)]
fn sources_spec_req_cl_001_reads_plcproj_library_references() {
    let dir = TempDir::new().unwrap();
    // A POU the project compiles, referenced by <Compile Include>.
    fs::write(
        dir.path().join("main.st"),
        "FUNCTION_BLOCK FB END_FUNCTION_BLOCK",
    )
    .unwrap();
    // A .plcproj declaring both reference shapes plus a skipped system library.
    fs::write(
        dir.path().join("proj.plcproj"),
        r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="main.st" />
    <PlaceholderReference Include="Tc2_System">
      <DefaultResolution>Tc2_System, * (Beckhoff Automation GmbH)</DefaultResolution>
      <Namespace>Tc2_System</Namespace>
    </PlaceholderReference>
    <LibraryReference Include="Tc2_Utilities,3.3.7.0,Beckhoff Automation GmbH">
      <Namespace>Tc2_Utilities</Namespace>
    </LibraryReference>
    <PlaceholderReference Include="VisuElems">
      <SystemLibrary>true</SystemLibrary>
    </PlaceholderReference>
  </ItemGroup>
</Project>"#,
    )
    .unwrap();

    let discovered = discover(dir.path()).unwrap();

    // Both vendor references are read; the system library is skipped.
    let names: Vec<&str> = discovered
        .library_references
        .iter()
        .map(|reference| reference.name.as_str())
        .collect();
    assert!(names.contains(&"Tc2_System"), "got: {names:?}");
    assert!(names.contains(&"Tc2_Utilities"), "got: {names:?}");
    assert!(
        !names.contains(&"VisuElems"),
        "system library must be skipped, got: {names:?}"
    );

    // The placeholder's Namespace and wildcard version were captured.
    let placeholder = discovered
        .library_references
        .iter()
        .find(|reference| reference.name.as_str() == "Tc2_System")
        .unwrap();
    assert_eq!(placeholder.namespace.as_deref(), Some("Tc2_System"));
    assert_eq!(placeholder.version.as_deref(), Some("*"));

    // The pinned LibraryReference's version was parsed from its Include field.
    let pinned = discovered
        .library_references
        .iter()
        .find(|reference| reference.name.as_str() == "Tc2_Utilities")
        .unwrap();
    assert_eq!(pinned.version.as_deref(), Some("3.3.7.0"));
    assert_eq!(pinned.namespace.as_deref(), Some("Tc2_Utilities"));
}

/// REQ-CL-sources-003: Resolution from a project's library reference to a
/// bundled library is by strict, case-sensitive name match.
#[spec_test(REQ_CL_sources_003)]
fn sources_spec_req_cl_003_reference_matched_by_strict_name() {
    let dir = TempDir::new().unwrap();
    write_library_package(
        dir.path(),
        "Tc2_System",
        "VAR_GLOBAL CONSTANT PI : LREAL := 3.14; END_VAR",
    );
    let registry = LibraryRegistry::with_root(dir.path());
    let declared_in = FileId::from_string("proj.plcproj");

    let reference = |name: &str, version: &str| LibraryReference {
        name: LibraryName::from(name),
        version: Some(version.to_string()),
        namespace: None,
        declared_in: declared_in.clone(),
    };

    // A `*` version resolves to the single bundled version by name alone.
    let (activated, diagnostics) = registry.resolve_references(&[reference("Tc2_System", "*")]);
    assert_eq!(activated, [LibraryName::from("Tc2_System")]);
    assert!(diagnostics.is_empty());

    // A pinned version that differs from the bundled one still resolves: the
    // version is not used to select a package (only the name is).
    let (activated, diagnostics) =
        registry.resolve_references(&[reference("Tc2_System", "9.9.9.9")]);
    assert_eq!(activated, [LibraryName::from("Tc2_System")]);
    assert!(diagnostics.is_empty());

    // A differently-cased name does NOT match -- matching is case-sensitive.
    let (activated, diagnostics) = registry.resolve_references(&[reference("tc2_system", "*")]);
    assert!(activated.is_empty(), "case-insensitive match leaked in");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, Problem::TwinCatLibraryNotFound.code());
}

/// REQ-CL-sources-004: If a project references a library IronPLC does not
/// bundle, the compiler emits a diagnostic that names the missing library.
#[spec_test(REQ_CL_sources_004)]
fn sources_spec_req_cl_004_diagnoses_unshipped_library() {
    let dir = TempDir::new().unwrap();
    write_library_package(
        dir.path(),
        "Tc2_System",
        "VAR_GLOBAL CONSTANT PI : LREAL := 3.14; END_VAR",
    );
    let registry = LibraryRegistry::with_root(dir.path());

    let missing = LibraryReference {
        name: LibraryName::from("Tc3_Module"),
        version: Some("*".to_string()),
        namespace: None,
        declared_in: FileId::from_string("proj.plcproj"),
    };
    let (activated, diagnostics) = registry.resolve_references(&[missing]);

    assert!(activated.is_empty());
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, Problem::TwinCatLibraryNotFound.code());
    // The diagnostic names the missing library so the resulting
    // undefined-symbol errors are explained.
    assert!(
        diagnostics[0].primary.message.contains("Tc3_Module"),
        "diagnostic must name the missing library: {}",
        diagnostics[0].primary.message
    );
}

/// REQ-CL-sources-009: A library reference whose name equals the name of a
/// project loaded alongside it is satisfied by that project's sources.
#[spec_test(REQ_CL_sources_009)]
fn sources_spec_req_cl_009_reference_satisfied_by_loaded_project() {
    let registry = LibraryRegistry::bundled();
    let reference = |name: &str| LibraryReference {
        name: LibraryName::from(name),
        version: Some("*".to_string()),
        namespace: None,
        declared_in: FileId::from_string("proj.plcproj"),
    };

    // Named by a loaded project: nothing activated, nothing diagnosed.
    let (activated, diagnostics) = registry
        .resolve_references_with_siblings(&[reference("UserLib")], &["UserLib".to_string()]);
    assert!(activated.is_empty());
    assert!(diagnostics.is_empty());

    // Not named by any loaded project: diagnosed as before.
    let (_, diagnostics) = registry
        .resolve_references_with_siblings(&[reference("UserLib")], &["OtherLib".to_string()]);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, Problem::TwinCatLibraryNotFound.code());
}

/// A reference to `name`, as read from a project file.
fn project_reference(name: &str) -> LibraryReference {
    LibraryReference {
        name: LibraryName::from(name),
        version: Some("*".to_string()),
        namespace: None,
        declared_in: FileId::from_string("proj.plcproj"),
    }
}

/// Writes a TwinCAT project whose `.plcproj` references each of `libraries`
/// and whose one source uses nothing from them.
fn write_project_referencing(dir: &std::path::Path, libraries: &[&str]) {
    fs::write(dir.join("main.st"), "FUNCTION_BLOCK FB END_FUNCTION_BLOCK").unwrap();
    let references: String = libraries
        .iter()
        .map(|name| format!("    <PlaceholderReference Include=\"{name}\" />\n"))
        .collect();
    fs::write(
        dir.join("proj.plcproj"),
        format!(
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="main.st" />
{references}  </ItemGroup>
</Project>"#
        ),
    )
    .unwrap();
}

/// REQ-CL-sources-015: A project loaded alongside records the references its
/// `.plcproj` declares, with each one's namespace.
#[spec_test(REQ_CL_sources_015)]
fn sources_spec_req_cl_015_project_records_its_references_with_namespaces() {
    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("main.st"),
        "FUNCTION_BLOCK FB END_FUNCTION_BLOCK",
    )
    .unwrap();
    fs::write(
        dir.path().join("Lib.plcproj"),
        r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="main.st" />
    <PlaceholderReference Include="Dep">
      <Namespace>D</Namespace>
    </PlaceholderReference>
  </ItemGroup>
</Project>"#,
    )
    .unwrap();

    let mut project = SourceProject::new();
    project.set_ignored_libraries(vec![LibraryName::from("Dep")]);
    project.initialize_from_directory(dir.path());

    let references = &project.project_references()["Lib"];
    assert_eq!(references.len(), 1);
    assert_eq!(references[0].name.as_str(), "Dep");
    assert_eq!(references[0].namespace.as_deref(), Some("D"));
}

/// REQ-CL-sources-010: A project-file library reference whose name equals an
/// ignored name activates no library and yields no P6016.
#[spec_test(REQ_CL_sources_010)]
fn sources_spec_req_cl_010_ignored_reference_activates_nothing_and_reports_nothing() {
    let dir = TempDir::new().unwrap();
    write_project_referencing(dir.path(), &["NotBundled"]);

    // Without ignoring, the unbundled reference is diagnosed.
    let mut project = SourceProject::new();
    let diagnostics = project.initialize_from_directory(dir.path());
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, Problem::TwinCatLibraryNotFound.code());

    // Ignored, it reports nothing and activates nothing.
    let mut project = SourceProject::new();
    project.set_ignored_libraries(vec![LibraryName::from("NotBundled")]);
    let diagnostics = project.initialize_from_directory(dir.path());
    assert!(diagnostics.is_empty(), "unexpected: {diagnostics:?}");
    assert!(!project
        .activated_libraries()
        .contains(&LibraryName::from("NotBundled")));
}

/// REQ-CL-sources-011: Matching an ignored name to a reference is by strict,
/// case-sensitive name.
#[spec_test(REQ_CL_sources_011)]
fn sources_spec_req_cl_011_ignored_name_matched_by_strict_name() {
    let registry = LibraryRegistry::bundled();

    let (_, diagnostics) = registry.resolve_references_with(
        &[project_reference("Tc3_Module")],
        &[],
        &[LibraryName::from("tc3_module")],
    );
    assert_eq!(diagnostics.len(), 1, "a differently cased name matched");
    assert_eq!(diagnostics[0].code, Problem::TwinCatLibraryNotFound.code());

    let (_, diagnostics) = registry.resolve_references_with(
        &[project_reference("Tc3_Module")],
        &[],
        &[LibraryName::from("Tc3_Module")],
    );
    assert!(diagnostics.is_empty());
}

/// REQ-CL-sources-012: An ignored reference activates nothing even when a
/// bundled library or a project loaded alongside has its name.
#[spec_test(REQ_CL_sources_012)]
fn sources_spec_req_cl_012_ignoring_wins_over_bundled_and_sibling() {
    let registry = LibraryRegistry::bundled();
    let ignored = [LibraryName::from("Tc2_System")];

    // A bundled library of that name is not activated.
    let (activated, diagnostics) =
        registry.resolve_references_with(&[project_reference("Tc2_System")], &[], &ignored);
    assert!(activated.is_empty(), "ignored bundled library activated");
    assert!(diagnostics.is_empty());

    // Nor when a sibling project also has the name.
    let (activated, diagnostics) = registry.resolve_references_with(
        &[project_reference("Tc2_System")],
        &["Tc2_System".to_string()],
        &ignored,
    );
    assert!(activated.is_empty());
    assert!(diagnostics.is_empty());
}

/// REQ-CL-sources-013: Ignoring a name that no project references has no
/// effect and reports nothing.
#[spec_test(REQ_CL_sources_013)]
fn sources_spec_req_cl_013_unreferenced_ignored_name_has_no_effect() {
    let registry = LibraryRegistry::bundled();
    let references = [project_reference("Tc2_System")];

    let without = registry.resolve_references_with(&references, &[], &[]);
    let with =
        registry.resolve_references_with(&references, &[], &[LibraryName::from("NeverReferenced")]);

    assert_eq!(with.0, without.0);
    assert!(with.1.is_empty());
    assert_eq!(with.0, [LibraryName::from("Tc2_System")]);
}

/// REQ-CL-sources-014: A reference whose name is not ignored is resolved as
/// today: it activates a bundled library, is satisfied by a sibling project, or
/// reports P6016.
#[spec_test(REQ_CL_sources_014)]
fn sources_spec_req_cl_014_reference_not_ignored_resolves_as_before() {
    let registry = LibraryRegistry::bundled();
    let references = [
        project_reference("Ignored"),
        project_reference("Tc2_System"),
        project_reference("UserLib"),
        project_reference("NotBundled"),
    ];

    let (activated, diagnostics) = registry.resolve_references_with(
        &references,
        &["UserLib".to_string()],
        &[LibraryName::from("Ignored")],
    );

    assert_eq!(activated, [LibraryName::from("Tc2_System")]);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, Problem::TwinCatLibraryNotFound.code());
    assert!(diagnostics[0].primary.message.contains("NotBundled"));
}

/// REQ-CL-sources-007: The manifest records the public references the library
/// was authored from (a non-empty `references` list), enforced as a provenance
/// conformance test that walks every bundled manifest.
///
/// This is the machine-checkable half of the authoring policy in
/// `specs/steering/compatibility-library-authoring.md`: every bundled library
/// must record a factual, non-empty list of the public references it was
/// authored from. The human-only half (no forbidden input was used, clearance
/// was performed) stays a reviewer responsibility.
#[spec_test(REQ_CL_sources_007)]
fn sources_spec_req_cl_007_provenance_references_recorded() {
    let registry = LibraryRegistry::bundled();
    let names = registry.library_names();

    // There is at least one bundled library to vouch for (guards against the
    // walk silently passing over an empty or misrooted registry).
    assert!(
        !names.is_empty(),
        "expected at least one bundled compatibility library"
    );

    for name in &names {
        // Loading validates the manifest is well-formed (`from_toml` rejects a
        // malformed or field-missing manifest) and, in particular, that its
        // `references` list is non-empty.
        let loaded = registry.load(name).unwrap_or_else(|diagnostic| {
            panic!("bundled library `{name}` must load: {diagnostic:?}")
        });
        assert!(
            !loaded.manifest.references.is_empty(),
            "bundled library `{name}` must record a non-empty `references` list"
        );
    }
}

// ---------------------------------------------------------------------------
// TwinCAT project discovery (`specs/design/twincat-project-discovery.md`)
// ---------------------------------------------------------------------------

/// A checked-in discovery test tree, e.g. `sln_case_mismatch`.
fn discovery_tree(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("test")
        .join("discovery")
        .join(name)
}

/// Whether `found` and `expected` name the same file. Compared by
/// canonical path, because on a filesystem that ignores case the declared
/// spelling is kept and the path differs by platform while the file does not.
fn same_file(found: &std::path::Path, expected: &std::path::Path) -> bool {
    fs::canonicalize(found).unwrap() == fs::canonicalize(expected).unwrap()
}

/// REQ-TPD-sources-001: A declared path that exists as written is used as
/// written.
#[spec_test(REQ_TPD_sources_001)]
fn sources_spec_req_tpd_001_declared_path_used_as_written_when_it_exists() {
    let tree = discovery_tree("plcproj_subdirectory_paths");

    let project = discover(&tree).unwrap();

    assert!(
        project.errors.is_empty(),
        "unexpected: {:?}",
        project.errors
    );
    assert_eq!(project.files, vec![tree.join("POUs").join("MAIN.TcPOU")]);
}

/// REQ-TPD-sources-002: A declared path that differs from the file on disk
/// only by case resolves to that file.
#[spec_test(REQ_TPD_sources_002)]
fn sources_spec_req_tpd_002_declared_path_matched_ignoring_case() {
    // `<Compile Include="POUs\FUNCTION_BLOCKS\FB_EQ2HOR.TcPOU">` naming
    // `POUs/FUNCTION_BLOCKS/FB_Eq2Hor.TcPOU`, as a project authored on
    // Windows can.
    let tree = discovery_tree("plcproj_case_mismatch");

    let project = discover(&tree).unwrap();

    assert!(
        project.errors.is_empty(),
        "unexpected: {:?}",
        project.errors
    );
    assert_eq!(project.files.len(), 1);
    assert!(same_file(
        &project.files[0],
        &tree
            .join("POUs")
            .join("FUNCTION_BLOCKS")
            .join("FB_Eq2Hor.TcPOU"),
    ));
}

/// REQ-TPD-sources-003: A declared path that matches more than one entry
/// ignoring case, and none exactly, is an error naming the candidates.
#[spec_test(REQ_TPD_sources_003)]
fn sources_spec_req_tpd_003_ambiguous_declared_path_is_an_error() {
    // Built at test time: a checked-in tree with two names that differ
    // only by case cannot be cloned onto a filesystem that ignores case.
    let dir = TempDir::new().unwrap();
    if !is_case_sensitive(dir.path()) {
        return;
    }
    fs::create_dir(dir.path().join("POUs")).unwrap();
    fs::write(dir.path().join("POUs").join("Main.TcPOU"), "").unwrap();
    fs::write(dir.path().join("POUs").join("main.TcPOU"), "").unwrap();
    fs::write(
        dir.path().join("project.plcproj"),
        r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="POUs\MAIN.TcPOU" />
  </ItemGroup>
</Project>"#,
    )
    .unwrap();

    let project = discover(dir.path()).unwrap();

    assert!(project.files.is_empty());
    assert_eq!(project.errors.len(), 1);
    let error = &project.errors[0];
    assert_eq!(error.code, Problem::TwinCatProjectFileNotFound.code());
    assert!(error.primary.message.contains("Main.TcPOU"));
    assert!(error.primary.message.contains("main.TcPOU"));

    // The same ambiguity in a `.sln` reference makes the solution
    // unresolvable.
    fs::create_dir(dir.path().join("Main")).unwrap();
    fs::create_dir(dir.path().join("main")).unwrap();
    let sln = dir.path().join("Solution.sln");
    fs::write(
        &sln,
        "Project(\"{B1E792BE-AA5F-4E3C-8C82-674BF9C0715B}\") = \"Main\", \"MAIN\\Main.tsproj\", \"{9406D69C-EBA9-4591-A513-578A75D14426}\"\nEndProject\n",
    )
    .unwrap();

    let error = discover(&sln).unwrap_err();

    assert_eq!(error.code, Problem::TwinCatProjectUnresolvable.code());
    assert!(error.primary.message.contains("differs only in case"));
}

/// REQ-TPD-sources-004: Every declared path in the `.sln` -> `.tsproj` ->
/// `.plcproj` -> source chain is matched ignoring case.
#[spec_test(REQ_TPD_sources_004)]
fn sources_spec_req_tpd_004_whole_manifest_chain_matched_ignoring_case() {
    // Solution.sln names `MAIN\main.tsproj` (on disk `Main/Main.tsproj`),
    // which names `runtime\RUNTIME.plcproj` (on disk
    // `Runtime/Runtime.plcproj`), which names `pous\live.tcpou` (on disk
    // `POUs/LIVE.TcPOU`).
    let tree = discovery_tree("sln_case_mismatch");

    let project = discover(&tree.join("Solution.sln")).unwrap();

    assert!(
        project.errors.is_empty(),
        "unexpected: {:?}",
        project.errors
    );
    assert_eq!(project.files.len(), 1);
    assert!(same_file(
        &project.files[0],
        &tree
            .join("Main")
            .join("Runtime")
            .join("POUs")
            .join("LIVE.TcPOU"),
    ));
}

/// REQ-TPD-sources-005: A directory that names no project is enumerated
/// without its TwinCAT files.
#[spec_test(REQ_TPD_sources_005)]
fn sources_spec_req_tpd_005_fallback_directory_skips_twincat_files() {
    // `main.st`, `config.xml`, `readme.txt` and `MAIN.TcPOU`, with no manifest.
    let tree = discovery_tree("mixed_file_types");

    let project = discover(&tree).unwrap();

    assert!(
        project.errors.is_empty(),
        "unexpected: {:?}",
        project.errors
    );
    assert_eq!(
        project.files,
        vec![tree.join("config.xml"), tree.join("main.st")]
    );
}

/// REQ-TPD-sources-006: A TwinCAT file named directly is not read, and is
/// reported as P6013 at the file.
#[spec_test(REQ_TPD_sources_006)]
fn sources_spec_req_tpd_006_twincat_file_named_directly_is_reported() {
    let file = discovery_tree("mixed_file_types").join("MAIN.TcPOU");

    let project = discover(&file).unwrap();

    assert!(project.files.is_empty());
    assert_eq!(project.errors.len(), 1);
    let error = &project.errors[0];
    assert_eq!(error.code, Problem::TwinCatFileOutsideProject.code());
    assert_eq!(error.primary.file_id, FileId::from_path(&file));
    assert_eq!(
        error.help,
        ["Name the project's .sln or .plcproj, or the folder that holds it."]
    );
}

/// REQ-TPD-sources-007: A PLC project saved as an independent project file
/// is followed from the `.tsproj` into `_Config/PLC/<name>.xti`, and from
/// there to its `.plcproj`; an `.xti` that cannot be read is P6012.
#[spec_test(REQ_TPD_sources_007)]
fn sources_spec_req_tpd_007_independent_project_file_followed() {
    // Main.tsproj names `Runtime.xti`, kept in `Main/_Config/PLC/`, whose
    // `PrjFilePath` names `..\..\Runtime\Runtime.plcproj`.
    let tree = discovery_tree("sln_xti_chain");

    let project = discover(&tree.join("Solution.sln")).unwrap();

    assert!(
        project.errors.is_empty(),
        "unexpected: {:?}",
        project.errors
    );
    assert_eq!(project.files.len(), 1);
    assert!(same_file(
        &project.files[0],
        &tree
            .join("Main")
            .join("Runtime")
            .join("POUs")
            .join("LIVE.TcPOU"),
    ));

    // The same `.tsproj` with no `_Config/PLC/Runtime.xti` beside it.
    let error = discover(&discovery_tree("sln_xti_missing").join("Solution.sln")).unwrap_err();

    assert_eq!(error.code, Problem::TwinCatProjectUnresolvable.code());
}

/// REQ-TPD-sources-008: A `..` in a declared path is resolved against the
/// component before it, so the path read and reported holds no detour.
#[spec_test(REQ_TPD_sources_008)]
fn sources_spec_req_tpd_008_parent_segment_resolved_from_path_text() {
    // The `.xti` in `Main/_Config/PLC/` names its project through
    // `..\..\Runtime\Runtime.plcproj`.
    let tree = discovery_tree("sln_xti_chain");

    let project = discover(&tree.join("Solution.sln")).unwrap();

    assert_eq!(
        project.files,
        vec![tree
            .join("Main")
            .join("Runtime")
            .join("POUs")
            .join("LIVE.TcPOU")]
    );
}

/// REQ-TPD-sources-009: A `.sln` that names a `.tspproj`, a standalone PLC
/// project, resolves to the `.plcproj` it names.
#[spec_test(REQ_TPD_sources_009)]
fn sources_spec_req_tpd_009_standalone_plc_project_followed_to_its_plcproj() {
    let tree = discovery_tree("sln_tspproj_chain");

    let project = discover(&tree).unwrap();

    assert!(
        project.errors.is_empty(),
        "unexpected: {:?}",
        project.errors
    );
    assert_eq!(
        project.files,
        vec![tree
            .join("Main")
            .join("Runtime")
            .join("POUs")
            .join("LIVE.TcPOU")]
    );
}

/// REQ-TPD-sources-010: A manifest that names a project file that does not
/// exist is reported on the manifest, at every link of the chain.
#[spec_test(REQ_TPD_sources_010)]
fn sources_spec_req_tpd_010_missing_project_file_reported_on_manifest_that_names_it() {
    let dir = TempDir::new().unwrap();
    let sln = dir.path().join("Solution.sln");
    let tsproj = dir.path().join("Main.tsproj");
    let chain = discovery_tree("sln_chain");
    fs::copy(chain.join("Solution.sln"), &sln).unwrap();

    // The solution names `Main.tsproj`, which is not there yet.
    let error = discover(dir.path()).unwrap_err();
    assert_eq!(error.code, Problem::TwinCatProjectUnresolvable.code());
    assert_eq!(error.primary.file_id, FileId::from_path(&sln));

    // `Main.tsproj` names `Runtime.plcproj`, which is not there.
    fs::copy(chain.join("Main.tsproj"), &tsproj).unwrap();
    let error = discover(dir.path()).unwrap_err();
    assert_eq!(error.code, Problem::TwinCatProjectFileNotFound.code());
    assert_eq!(error.primary.file_id, FileId::from_path(&tsproj));

    // `Main.tsproj` names `Runtime.xti`, which is not there.
    let tree = discovery_tree("sln_xti_missing");
    let error = discover(&tree).unwrap_err();
    assert_eq!(error.code, Problem::TwinCatProjectUnresolvable.code());
    assert_eq!(
        error.primary.file_id,
        FileId::from_path(&tree.join("Main").join("Main.tsproj"))
    );
}

/// REQ-TPD-sources-011: With no profile given, a path that is a TwinCAT
/// project selects `twincat`, and any other path leaves the default.
#[spec_test(REQ_TPD_sources_011)]
fn sources_spec_req_tpd_011_twincat_project_selects_twincat_profile() {
    let twincat = SelectedProfile {
        profile: Profile::TwinCat,
        source: ProfileSource::Project,
    };
    for paths in [
        vec![discovery_tree("plcproj_only")],
        vec![discovery_tree("plcproj_only").join("project.plcproj")],
        vec![discovery_tree("sln_chain")],
        // One TwinCAT project is enough.
        vec![
            discovery_tree("loose_st_files"),
            discovery_tree("plcproj_only"),
        ],
    ] {
        assert_eq!(select_profile(None, None, &paths), twincat, "{paths:?}");
    }

    for name in [
        "loose_st_files",
        "beremiz",
        // TwinCAT files, but no manifest.
        "mixed_file_types",
        // Two manifests name no single project.
        "two_plcproj",
        // A solution of some other product.
        "sln_names_no_plcproj",
    ] {
        assert_eq!(
            select_profile(None, None, &[discovery_tree(name)]),
            SelectedProfile::default(),
            "{name}"
        );
    }
    let no_paths: [&std::path::Path; 0] = [];
    assert_eq!(
        select_profile(None, None, &no_paths),
        SelectedProfile::default()
    );
}

/// REQ-TPD-sources-012: A profile the user names always wins, even when it
/// is the default one.
#[spec_test(REQ_TPD_sources_012)]
fn sources_spec_req_tpd_012_given_profile_wins_over_project() {
    let project = [discovery_tree("plcproj_only")];

    for profile in Profile::ALL {
        assert_eq!(
            select_profile(Some(*profile), Some(Profile::Codesys), &project),
            SelectedProfile {
                profile: *profile,
                source: ProfileSource::Given,
            }
        );
    }
}
