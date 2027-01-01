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
    let output = Command::cargo_bin("ironplcc")
        .unwrap()
        .args(["check", "--profile", "twincat"])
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
    let access = FileAccess::within(&[allowed]).unwrap();
    let files = FilesInput {
        paths: Some(paths.iter().map(|p| p.display().to_string()).collect()),
        ..FilesInput::default()
    };
    let response = check::build_response(
        files.with_access(Some(&access)),
        &json!({ "profile": "twincat" }),
    );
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
