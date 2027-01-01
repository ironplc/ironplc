//! Spec conformance for loading a project with access limited to some folders
//! (REQ-ARC-sources-001).

use std::fs;
use std::path::{Path, PathBuf};

use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_parser::options::CompilerOptions;
use rstest::rstest;
use spec_test_macro::spec_test;
use tempfile::TempDir;

use crate::{loading, FileAccess, SourceProject};

/// A tree holding `files`, each a `/`-separated path and its text, in which
/// only the folder `in` may be read.
fn tree(files: &[(&str, &str)]) -> (TempDir, FileAccess) {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join("in")).unwrap();
    for (file, text) in files {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let access = FileAccess::within(&[dir.path().join("in")]).unwrap();
    (dir, access)
}

fn load(path: PathBuf, access: &FileAccess) -> (SourceProject, Vec<Diagnostic>) {
    loading::load(&[path], CompilerOptions::default(), &[], &[], access)
}

fn codes(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics.iter().map(|d| d.code.as_str()).collect()
}

fn plcproj(include: &str) -> String {
    format!(
        r#"<Project><ItemGroup><Compile Include="main.st"/><Compile Include="{include}"/></ItemGroup></Project>"#
    )
}

const MAIN: &str = "PROGRAM main END_PROGRAM";

/// REQ-ARC-sources-001: A source file outside the allowed folders is not
/// read, and the report does not tell whether it exists. The project's other
/// files still load.
#[spec_test(REQ_ARC_sources_001)]
fn sources_spec_req_arc_001_plcproj_names_file_outside() {
    for include in [
        r"..\out\secret.st",
        r"..\out\missing.st",
        r"..\OUT\secret.st",
        r"\\server\share\secret.st",
        "/etc/hosts",
    ] {
        let text = plcproj(include);
        let (dir, access) = tree(&[
            ("in/p.plcproj", text.as_str()),
            ("in/main.st", MAIN),
            ("out/secret.st", "PROGRAM secret END_PROGRAM"),
        ]);

        let (project, diagnostics) = load(dir.path().join("in"), &access);

        assert_eq!(codes(&diagnostics), ["P6015"], "{include}");
        assert!(diagnostics[0]
            .primary
            .file_id
            .to_string()
            .ends_with("p.plcproj"));
        assert_eq!(project.len(), 1, "{include}");
    }
}

/// A `.sln` and a `.tsproj` that lead outside are not followed.
#[rstest]
#[case::sln_to_tsproj(r"..\out\a.tsproj", "in/a.tsproj", "")]
#[case::tsproj_to_plcproj("a.tsproj", "in/a.tsproj", r#"PrjFilePath="..\out\p.plcproj""#)]
fn load_when_manifest_names_manifest_outside_then_p6015(
    #[case] tsproj: &str,
    #[case] tsproj_file: &str,
    #[case] attribute: &str,
) {
    let sln = format!(r#"Project("{{T}}") = "a", "{tsproj}", "{{G}}""#);
    let text =
        format!("<TcSmProject><Project><Plc><Project {attribute}/></Plc></Project></TcSmProject>");
    let (dir, access) = tree(&[
        ("in/s.sln", sln.as_str()),
        (tsproj_file, text.as_str()),
        ("out/a.tsproj", text.as_str()),
        ("out/p.plcproj", "<Project/>"),
    ]);

    let (project, diagnostics) = load(dir.path().join("in/s.sln"), &access);

    assert_eq!(codes(&diagnostics), ["P6015"]);
    assert!(project.is_empty());
}

/// A folder's files and manifests that are links to somewhere outside are not
/// read, whichever kind of project the folder would be.
#[cfg(unix)]
#[rstest]
#[case::plcproj("p.plcproj", "out/p.plcproj", &["P6015"])]
#[case::beremiz("plc.xml", "out/plc.xml", &["P6015"])]
#[case::loose_file_is_not_enumerated("loose.st", "out/loose.st", &[])]
#[case::folder_is_not_enumerated("linked", "out", &[])]
fn load_when_link_leads_outside_then_not_read(
    #[case] link: &str,
    #[case] target: &str,
    #[case] expected: &[&str],
) {
    let (dir, access) = tree(&[
        ("out/p.plcproj", "<Project/>"),
        ("out/plc.xml", "<project/>"),
        ("out/loose.st", MAIN),
    ]);
    std::os::unix::fs::symlink(dir.path().join(target), dir.path().join("in").join(link)).unwrap();

    let (project, diagnostics) = load(dir.path().join("in"), &access);

    assert_eq!(codes(&diagnostics), expected);
    assert!(project.is_empty());
}

/// A file listed in the project that is a link to somewhere outside.
#[cfg(unix)]
#[test]
fn load_when_listed_file_is_link_outside_then_p6015() {
    let text = plcproj("link.st");
    let (dir, access) = tree(&[
        ("in/p.plcproj", text.as_str()),
        ("in/main.st", MAIN),
        ("out/secret.st", MAIN),
    ]);
    std::os::unix::fs::symlink(
        dir.path().join("out/secret.st"),
        dir.path().join("in/link.st"),
    )
    .unwrap();

    let (project, diagnostics) = load(dir.path().join("in"), &access);

    assert_eq!(codes(&diagnostics), ["P6015"]);
    assert_eq!(project.len(), 1);
}

#[test]
fn load_when_project_in_allowed_folder_then_same_as_unrestricted() {
    let text = plcproj("missing.st");
    let (dir, access) = tree(&[("in/p.plcproj", text.as_str()), ("in/main.st", MAIN)]);
    let path = || dir.path().join("in");

    let (project, diagnostics) = load(path(), &access);
    let (unrestricted, expected) = load(path(), &FileAccess::unrestricted());

    assert_eq!(codes(&diagnostics), ["P6004"]);
    assert_eq!(codes(&diagnostics), codes(&expected));
    assert_eq!(project.len(), unrestricted.len());
}

#[test]
fn load_when_path_outside_then_p6015_names_allowed_folders() {
    let (dir, access) = tree(&[("out/a.st", MAIN)]);

    let (project, diagnostics) = load(dir.path().join("out/a.st"), &access);

    assert_eq!(codes(&diagnostics), ["P6015"]);
    let allowed: &Path = access.folders()[0];
    assert!(diagnostics[0]
        .primary
        .message
        .contains(&allowed.display().to_string()));
    assert!(project.is_empty());
}
