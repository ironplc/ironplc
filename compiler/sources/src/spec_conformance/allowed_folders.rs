//! Spec conformance for loading a project with access limited to some folders
//! (REQ-ARC-sources-001).

use std::fs;
use std::path::{Path, PathBuf};

use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_parser::options::CompilerOptions;
use rstest::rstest;
use spec_test_macro::spec_test;
use tempfile::TempDir;

use crate::configuration::Configuration;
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

/// The text of the file the first problem is reported on that the problem
/// covers.
fn reported_text(diagnostics: &[Diagnostic]) -> String {
    let primary = &diagnostics[0].primary;
    let text = crate::text_of(&primary.file_id).unwrap();
    text[primary.location.start..primary.location.end].to_string()
}

const SLN: &str = "\u{feff}\nProject(\"{T}\") = \"Name\", \"@\", \"{G}\"\nEndProject\n";
const TSPROJ: &str = "\u{feff}<TcSmProject>\n <Project><Plc><Project PrjFilePath=\"@\"/></Plc></Project></TcSmProject>";
const TSPROJ_TO_XTI: &str =
    "<TcSmProject>\n <Project><Plc><Project File=\"@\"/></Plc></Project></TcSmProject>";
const PLCPROJ: &str =
    "\u{feff}<Project>\n <ItemGroup>\n  <Compile Include=\"@\"/></ItemGroup></Project>";

/// REQ-TPD-sources-013: A problem with a path a project file names is
/// reported on the text that names it, and the message holds that text. Each
/// case puts `bad` in the last of `files`, whose `@` names a path.
#[rstest]
#[case::sln("in/s.sln", SLN, r"Gone\a.tsproj", "P6012")]
#[case::sln_outside("in/s.sln", SLN, r"..\out\a.tsproj", "P6015")]
#[case::tsproj("in/a.tsproj", TSPROJ, r"Gone\p.plcproj", "P6004")]
#[case::tsproj_outside("in/a.tsproj", TSPROJ, r"..\out\p.plcproj", "P6015")]
#[case::xti("in/a.tsproj", TSPROJ_TO_XTI, "gone.xti", "P6012")]
#[case::plcproj("in/p.plcproj", PLCPROJ, r"Gone\a.st", "P6004")]
#[case::plcproj_outside("in/p.plcproj", PLCPROJ, r"..\out\a.st", "P6015")]
fn load_when_named_path_is_bad_then_reported_on_text_that_names_it(
    #[case] file: &str,
    #[case] template: &str,
    #[case] bad: &str,
    #[case] code: &str,
) {
    let sln = SLN.replace('@', "a.tsproj");
    let text = template.replace('@', bad);
    let mut files = vec![(file, text.as_str())];
    if file.ends_with(".tsproj") {
        files.push(("in/s.sln", sln.as_str()));
    }
    let (dir, access) = tree(&files);
    let start = match file.ends_with(".plcproj") {
        true => "in/p.plcproj",
        false => "in/s.sln",
    };

    let (_, diagnostics) = load(dir.path().join(start), &access);

    assert_eq!(codes(&diagnostics), [code]);
    assert!(diagnostics[0]
        .primary
        .file_id
        .to_string()
        .ends_with(file.trim_start_matches("in/")));
    assert_eq!(reported_text(&diagnostics), bad);
    if code == "P6015" {
        assert!(diagnostics[0].primary.message.contains(bad));
    }
}

#[spec_test(REQ_TPD_sources_013)]
fn sources_spec_req_tpd_013_compile_entry_reported_where_named() {
    let text = plcproj("missing.st");
    let (dir, access) = tree(&[("in/p.plcproj", text.as_str()), ("in/main.st", MAIN)]);

    let (_, diagnostics) = load(dir.path().join("in"), &access);

    assert_eq!(reported_text(&diagnostics), "missing.st");
}

/// REQ-ARC-sources-002: A configuration file is looked for in the allowed
/// folders only, and one that is a link to outside them is reported.
#[spec_test(REQ_ARC_sources_002)]
fn sources_spec_req_arc_002_configuration_file_in_allowed_folders() {
    let (dir, access) = tree(&[
        ("ironplc.toml", "profile = \"codesys\""),
        ("in/plc/main.st", MAIN),
    ]);
    let paths = [dir.path().join("in/plc/main.st")];

    // The command line finds the file above the allowed folder.
    assert!(Configuration::for_paths(&paths).unwrap().file.is_some());
    let found = Configuration::for_paths_within(&paths, &access).unwrap();
    assert!(found.file.is_none());

    fs::write(dir.path().join("in/ironplc.toml"), "profile = \"twincat\"").unwrap();
    let found = Configuration::for_paths_within(&paths, &access).unwrap();
    assert!(found.selection.profile.is_some());
}

#[cfg(unix)]
#[test]
fn for_paths_within_when_configuration_file_is_link_outside_then_p6015() {
    let (dir, access) = tree(&[("out/secret", "x"), ("in/main.st", MAIN)]);
    std::os::unix::fs::symlink(
        dir.path().join("out/secret"),
        dir.path().join("in/ironplc.toml"),
    )
    .unwrap();

    let error = Configuration::for_paths_within(&[dir.path().join("in")], &access).unwrap_err();

    assert_eq!(error.code, "P6015");
    assert!(!error.primary.message.contains("out"));
}
