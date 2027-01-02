//! The MCP server's `check` tool reports what `ironplcc check` reports for the
//! same paths (REQ-ARC-cli-001).
//!
//! The comparison is of problem code and position, so neither can lose, add
//! or move a problem without the other. It is made on projects that pass and
//! on ones that do not: two front ends that both load nothing would agree.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use ironplc_mcp::tools::{check, project::FilesInput};
use ironplc_sources::{FileAccess, Source};
use rstest::rstest;
use serde_json::{json, Value};
use spec_test_macro::spec_test;

#[allow(dead_code)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}

/// A problem as both front ends give it: its code, and `file:line:column`.
type Found = (String, String);

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/test")
}

/// What `ironplcc check` reports for `paths`, sorted.
fn from_command_line(paths: &[PathBuf]) -> Vec<Found> {
    command_line(paths, &["--profile", "twincat"])
}

fn command_line(paths: &[PathBuf], options: &[&str]) -> Vec<Found> {
    let output = Command::cargo_bin("ironplcc")
        .unwrap()
        .arg("check")
        .args(options)
        .args(paths)
        .output()
        .unwrap();
    let text = strip_ansi(&String::from_utf8(output.stderr).unwrap());

    let mut found = Vec::new();
    let mut code = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("error[") {
            code = rest.split(']').next().map(str::to_string);
        } else if let (Some((_, position)), Some(code)) = (line.split_once("┌─ "), code.take())
        {
            found.push((code, position.to_string()));
        }
    }
    assert_eq!(
        found.is_empty(),
        output.status.success(),
        "every failure must be read from the output: {text}"
    );
    found.sort();
    found
}

/// What the MCP `check` tool reports for `paths`, sorted.
fn from_mcp(paths: &[PathBuf], allowed: &Path) -> Vec<Found> {
    mcp(paths, allowed, json!({ "profile": "twincat" }))
}

fn mcp(paths: &[PathBuf], allowed: &Path, options: Value) -> Vec<Found> {
    let access = FileAccess::within(&[allowed]).unwrap();
    let files = FilesInput {
        paths: Some(paths.iter().map(|p| p.display().to_string()).collect()),
        ..FilesInput::default()
    };
    let response = check::build_response(files.with_access(Some(&access)), &options);
    assert_eq!(response.ok, response.diagnostics.is_empty());
    let mut found: Vec<Found> = response.diagnostics.iter().map(position).collect();
    found.sort();
    found
}

/// The command line gives a line and a column where the tool gives a byte
/// offset, and the start of the file for a file that is not source.
fn position(diagnostic: &Value) -> Found {
    let file = diagnostic["file"].as_str().unwrap();
    let start = diagnostic["start"].as_u64().unwrap() as usize;
    let source = Source::try_from_file_id(
        &ironplc_dsl::core::FileId::from_string(file),
        Default::default(),
    );
    let before = match &source {
        Ok(source) => &source.as_string()[..start],
        Err(_) => "",
    };
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    (
        diagnostic["code"].as_str().unwrap().to_string(),
        format!("{file}:{line}:{column}"),
    )
}

fn strip_ansi(text: &str) -> String {
    let mut plain = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("\u{1b}[") {
        plain.push_str(before);
        rest = after.split_once('m').map_or("", |(_, after)| after);
    }
    plain + rest
}

/// Every vendor library the projects reference is bundled, so both pass.
#[rstest]
#[case::tc2_system("twincat_tc2_system_solution")]
#[case::tc2_math("twincat_tc2_math_solution")]
#[case::tc2_utilities("twincat_tc2_utilities_solution")]
#[case::no_library("twincat_method_solution")]
fn check_when_project_references_bundled_libraries_then_mcp_and_command_line_pass(
    #[case] project: &str,
) {
    let paths = [fixtures().join(project)];

    assert_eq!(from_command_line(&paths), []);
    assert_eq!(from_mcp(&paths, &fixtures()), []);
}

#[spec_test(REQ_ARC_cli_001)]
fn check_when_library_not_bundled_then_mcp_reports_what_command_line_does() {
    let paths = [fixtures().join("twincat_unused_references_project")];

    let expected = from_command_line(&paths);

    assert_eq!(expected.len(), 2);
    assert_eq!(from_mcp(&paths, &fixtures()), expected);
}

/// The project `name` in `dir`, whose one file holds `source` and which
/// references `library`.
fn write_project(dir: &Path, name: &str, source: &str, library: &str) -> PathBuf {
    let folder = dir.join(name);
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("main.st"), source).unwrap();
    std::fs::write(
        folder.join(format!("{name}.plcproj")),
        format!(
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <PropertyGroup><Name>{name}</Name></PropertyGroup>
  <ItemGroup>
    <Compile Include="main.st" />
    <PlaceholderReference Include="{library}"/>
  </ItemGroup>
</Project>"#
        ),
    )
    .unwrap();
    folder
}

/// One project references the other by name (REQ-CL-sources-009), and each
/// has a problem, so that there is something to compare.
#[test]
fn check_when_two_projects_loaded_together_then_mcp_reports_what_command_line_does() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let lib = write_project(
        &root,
        "Unit",
        "FUNCTION_BLOCK FB_Test VAR a : INT; END_VAR\na := missing_in_lib; END_FUNCTION_BLOCK",
        "Tc2_System",
    );
    let verifier = write_project(
        &root,
        "Verifier",
        "PROGRAM MAIN VAR t : Unit.FB_Test; END_VAR\nt(); missing_in_user := 1; END_PROGRAM",
        "Unit",
    );

    let together = from_command_line(&[verifier.clone(), lib.clone()]);
    let alone = from_command_line(std::slice::from_ref(&verifier));

    assert_eq!(from_mcp(&[verifier.clone(), lib], &root), together);
    assert_eq!(from_mcp(std::slice::from_ref(&verifier), &root), alone);
    let codes = |found: &[Found]| found.iter().any(|(code, _)| code == "P6011");
    assert!(!codes(&together), "{together:?}");
    assert!(codes(&alone), "{alone:?}");
}

/// With no option given, both take the options of the project: the profile it
/// selects, or those in its `ironplc.toml`. A listed file that is missing
/// gives a problem in the `.plcproj` to compare the position of.
#[rstest]
#[case::project_selects(None)]
#[case::file_names_profile(Some("profile = \"iec61131-3-ed2\""))]
#[case::file_ignores_library(Some("ignore-library = [\"NotBundled\"]"))]
#[case::file_is_wrong(Some("profile = \"nothing\""))]
fn check_when_no_option_given_then_mcp_uses_same_options_as_command_line(
    #[case] configuration: Option<&str>,
) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let project = write_project(
        &root,
        "Plc",
        "PROGRAM MAIN VAR p : POINTER TO INT; END_VAR missing := 1; END_PROGRAM",
        "NotBundled",
    );
    let manifest = project.join("Plc.plcproj");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let missing = "<Compile Include=\"main.st\" />\n    <Compile Include=\"Gone.st\" />";
    std::fs::write(
        &manifest,
        text.replace("<Compile Include=\"main.st\" />", missing),
    )
    .unwrap();
    if let Some(configuration) = configuration {
        std::fs::write(project.join("ironplc.toml"), configuration).unwrap();
    }
    let paths = [project];

    let expected = command_line(&paths, &[]);

    assert!(!expected.is_empty());
    assert_eq!(mcp(&paths, &root, json!({})), expected);
    if configuration != Some("profile = \"nothing\"") {
        let at_entry = format!("{}:5:23", manifest.display());
        assert!(
            expected.contains(&("P6004".into(), at_entry)),
            "{expected:?}"
        );
    }
}
