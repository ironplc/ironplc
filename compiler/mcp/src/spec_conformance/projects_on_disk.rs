//! Spec conformance for projects read from disk and for vendor libraries
//! (REQ-STL-mcp-006, REQ-STL-mcp-007, REQ-ARC-mcp-012, REQ-ARC-mcp-014 to
//! REQ-ARC-mcp-016). That `check` reports what `ironplcc check` does is tested
//! in the `ironplc-cli` crate, which has both (REQ-ARC-cli-001).

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use ironplc_sources::FileAccess;
use serde_json::{json, Value};
use spec_test_macro::spec_test;
use tempfile::TempDir;

use crate::cache::ContainerCache;
use crate::tools;
use crate::tools::common::SourceInput;
use crate::tools::project::{FilesInput, ProjectFiles};

/// Uses `PI`, which `Tc2_System` declares, and declares one thing of each
/// kind a listing shows.
const SOURCE: &str = "TYPE E_Mode : (Idle, Busy); END_TYPE
FUNCTION F_Twice : LREAL VAR_INPUT x : LREAL; END_VAR F_Twice := x + x; END_FUNCTION
FUNCTION_BLOCK FB_Turn VAR_OUTPUT a : LREAL; END_VAR a := F_Twice(PI); END_FUNCTION_BLOCK
PROGRAM MAIN VAR_OUTPUT a : LREAL; END_VAR VAR fb : FB_Turn; m : E_Mode; END_VAR
fb(a => a); m := Busy; END_PROGRAM";

/// A temporary folder with a project in `Plc/` that references `library`.
struct Disk {
    dir: TempDir,
    access: FileAccess,
}

impl Disk {
    fn with_reference(library: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let plc = dir.path().join("Plc");
        fs::create_dir(&plc).unwrap();
        fs::write(plc.join("main.st"), SOURCE).unwrap();
        fs::write(
            plc.join("Plc.plcproj"),
            format!(
                r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="main.st" />
    <PlaceholderReference Include="{library}"/>
  </ItemGroup>
</Project>"#
            ),
        )
        .unwrap();
        let access = FileAccess::within(&[&plc]).unwrap();
        Disk { dir, access }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }
}

fn paths(paths: &[PathBuf]) -> FilesInput {
    FilesInput {
        paths: Some(paths.iter().map(|p| p.display().to_string()).collect()),
        ..FilesInput::default()
    }
}

fn sources() -> Vec<SourceInput> {
    vec![SourceInput {
        name: "main.st".into(),
        content: SOURCE.into(),
        project: None,
    }]
}

fn options() -> Value {
    json!({ "profile": "twincat" })
}

/// What each tool that analyzes source answers for `files`, by tool name.
fn every_tool(files: ProjectFiles) -> Vec<(&'static str, Value)> {
    let options = options();
    let cache = Mutex::new(ContainerCache::new(4, 1 << 20));
    fn json(response: impl serde::Serialize) -> Value {
        serde_json::to_value(response).unwrap()
    }
    vec![
        ("parse", json(tools::parse::build_response(files, &options))),
        ("check", json(tools::check::build_response(files, &options))),
        (
            "symbols",
            json(tools::symbols::build_response(files, &options, None)),
        ),
        (
            "project_manifest",
            json(tools::project_manifest::build_response(files, &options)),
        ),
        (
            "project_io",
            json(tools::project_io::build_response(files, &options)),
        ),
        (
            "pou_scope",
            json(tools::pou_scope::build_response(files, &options, "FB_Turn")),
        ),
        (
            "pou_lineage",
            json(tools::pou_lineage::build_response(
                files, &options, "FB_Turn",
            )),
        ),
        (
            "types_all",
            json(tools::types_all::build_response(files, &options)),
        ),
        (
            "compile",
            json(tools::compile::build_response(
                files, &options, false, &cache,
            )),
        ),
    ]
}

fn codes(response: &Value) -> Vec<&str> {
    response["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect()
}

/// Requires every tool to refuse `files` with the one problem `code`.
fn assert_every_tool_refuses(files: ProjectFiles, code: &str) {
    for (tool, response) in every_tool(files) {
        assert_eq!(response["ok"], false, "{tool}");
        assert_eq!(codes(&response)[0], code, "{tool}: {response}");
    }
}

/// REQ-STL-mcp-006: The server reads only in the folders it was given, and
/// none when it was given none.
#[spec_test(REQ_STL_mcp_006)]
fn mcp_spec_req_stl_006_reads_only_allowed_folders() {
    let disk = Disk::with_reference("Tc2_System");
    fs::write(disk.path("outside.st"), "PROGRAM p END_PROGRAM").unwrap();

    let inside = paths(&[disk.path("Plc")]);
    let not_allowed = inside.with_access(None);
    assert_every_tool_refuses(not_allowed, "P8001");
    let response = tools::check::build_response(not_allowed, &options());
    let message = response.diagnostics[0]["message"].as_str().unwrap();
    assert!(message.contains("--allow-dir"), "{message}");

    for outside in ["outside.st", "missing.st", "Plc/../outside.st"] {
        let input = paths(&[disk.path(outside)]);
        let response =
            tools::check::build_response(input.with_access(Some(&disk.access)), &options());
        assert!(!response.ok);
        assert_eq!(response.diagnostics[0]["code"], "P6015", "{outside}");
    }
}

/// REQ-STL-mcp-007: A call gives `sources` or `paths`, and each path is
/// absolute.
#[spec_test(REQ_STL_mcp_007)]
fn mcp_spec_req_stl_007_sources_or_paths() {
    let disk = Disk::with_reference("Tc2_System");
    let access = Some(&disk.access);

    for (tool, response) in every_tool(paths(&[disk.path("Plc")]).with_access(access)) {
        assert_eq!(response["ok"], true, "{tool}: {response}");
    }

    let both = FilesInput {
        sources: Some(sources()),
        ..paths(&[disk.path("Plc")])
    };
    assert_every_tool_refuses(both.with_access(access), "P8001");
    assert_every_tool_refuses(FilesInput::default().with_access(access), "P8001");
    assert_every_tool_refuses(paths(&[]).with_access(access), "P8001");
    assert_every_tool_refuses(paths(&["Plc".into()]).with_access(access), "P8001");
}

/// REQ-ARC-mcp-012: The name of a `sources` entry is never a path to read.
#[spec_test(REQ_ARC_mcp_012)]
fn mcp_spec_req_arc_012_source_name_is_not_a_path() {
    let disk = Disk::with_reference("Tc2_System");
    let input = FilesInput {
        sources: Some(vec![SourceInput {
            name: disk.path("Plc/main.st").display().to_string(),
            content: "PROGRAM Sent END_PROGRAM".into(),
            project: None,
        }]),
        ..FilesInput::default()
    };

    let response =
        tools::project_manifest::build_response(input.with_access(Some(&disk.access)), &options());

    assert_eq!(response.programs, ["Sent"]);
}

/// REQ-ARC-mcp-014: A project on disk activates the libraries it references,
/// and a problem loading it is reported and stops `compile`.
#[spec_test(REQ_ARC_mcp_014)]
fn mcp_spec_req_arc_014_paths_load_as_command_line_does() {
    let bundled = Disk::with_reference("Tc2_System");
    let input = paths(&[bundled.path("Plc/Plc.plcproj")]);
    let response =
        tools::check::build_response(input.with_access(Some(&bundled.access)), &options());
    assert!(response.ok, "{:?}", response.diagnostics);

    // `Tc2_System` is activated by name, so the missing library is the only
    // problem.
    let missing = Disk::with_reference("NotBundled");
    let input = FilesInput {
        libraries: vec!["Tc2_System".into()],
        ..paths(&[missing.path("Plc")])
    };
    for (tool, response) in every_tool(input.with_access(Some(&missing.access))) {
        assert_eq!(codes(&response), ["P6011"], "{tool}");
        if tool == "compile" {
            assert_eq!(response["container_id"], Value::Null);
        }
    }
}

/// REQ-ARC-mcp-015: `libraries` activates a library, and `ignored_libraries`
/// ignores a reference to one.
#[spec_test(REQ_ARC_mcp_015)]
fn mcp_spec_req_arc_015_libraries_are_named() {
    let without = FilesInput {
        sources: Some(sources()),
        ..FilesInput::default()
    };
    assert!(!tools::check::build_response(without.with_access(None), &options()).ok);

    let with = FilesInput {
        libraries: vec!["Tc2_System".into()],
        ..without
    };
    for (tool, response) in every_tool(with.with_access(None)) {
        assert_eq!(response["ok"], true, "{tool}: {response}");
    }

    // A name is matched against the bundled libraries, and never followed as
    // a path.
    let unknown = FilesInput {
        sources: Some(sources()),
        libraries: vec!["../libs/Tc2_System".into()],
        ..FilesInput::default()
    };
    let response = tools::check::build_response(unknown.with_access(None), &options());
    assert_eq!(response.diagnostics[0]["code"], "P6011");

    let disk = Disk::with_reference("NotBundled");
    let ignoring = FilesInput {
        libraries: vec!["Tc2_System".into()],
        ignored_libraries: vec!["NotBundled".into()],
        ..paths(&[disk.path("Plc")])
    };
    let response =
        tools::check::build_response(ignoring.with_access(Some(&disk.access)), &options());
    assert!(response.ok, "{:?}", response.diagnostics);
}

/// REQ-ARC-mcp-016: A listing holds what the project declares, and a library's
/// declaration is found by name.
#[spec_test(REQ_ARC_mcp_016)]
fn mcp_spec_req_arc_016_listings_leave_out_libraries() {
    let input = FilesInput {
        sources: Some(sources()),
        libraries: vec![
            "Tc2_Standard".into(),
            "Tc2_System".into(),
            "Tc2_Utilities".into(),
        ],
        ..FilesInput::default()
    };
    let files = input.with_access(None);
    let options = options();

    let symbols = tools::symbols::build_response(files, &options, None);
    assert!(symbols.ok, "{:?}", symbols.diagnostics);
    let names: Vec<&str> = symbols
        .programs
        .iter()
        .map(|p| p.name.as_str())
        .chain(symbols.functions.iter().map(|f| f.name.as_str()))
        .chain(symbols.function_blocks.iter().map(|fb| fb.name.as_str()))
        .chain(symbols.types.iter().map(|t| t.name.as_str()))
        .collect();
    assert_eq!(names, ["MAIN", "F_Twice", "FB_Turn", "E_Mode"]);

    let manifest = tools::project_manifest::build_response(files, &options);
    assert_eq!(manifest.functions.len(), 1);
    assert_eq!(manifest.function_blocks, ["FB_Turn"]);
    assert_eq!(manifest.enumerations, ["E_Mode"]);
    assert!(manifest.structures.is_empty() && manifest.strings.is_empty());

    let types = tools::types_all::build_response(files, &options);
    assert_eq!(types.types.len(), 1);

    let io = tools::project_io::build_response(files, &options);
    assert!(!io.outputs.iter().any(|entry| entry.name == "PI"));

    let found = tools::symbols::build_response(files, &options, Some("F_ToUCase"));
    assert_eq!(found.functions.len(), 1, "{:?}", found.diagnostics);
    assert!(found.types.iter().any(|t| t.name == "T_MaxString"));
}

/// REQ-ARC-mcp-017: With `paths`, an option is the call's, else the one
/// `ironplc.toml` names, else what the project selects.
#[spec_test(REQ_ARC_mcp_017)]
fn mcp_spec_req_arc_017_project_names_options() {
    let disk = Disk::with_reference("NotBundled");
    let input = FilesInput {
        libraries: vec!["Tc2_System".into()],
        ..paths(&[disk.path("Plc")])
    };
    let check = |options: Value| {
        let response =
            tools::check::build_response(input.with_access(Some(&disk.access)), &options);
        serde_json::to_value(response).unwrap()
    };

    // The project selects `twincat`, without which the source and the
    // library do not compile.
    assert_eq!(codes(&check(json!({}))), ["P6011"]);

    let file = disk.path("Plc/ironplc.toml");
    fs::write(&file, "ignore-library = [\"NotBundled\"]").unwrap();
    assert_eq!(check(json!({}))["ok"], true);

    fs::write(
        &file,
        "profile = \"iec61131-3-ed2\"\nignore-library = [\"NotBundled\"]",
    )
    .unwrap();
    assert_eq!(check(json!({}))["ok"], false);
    assert_eq!(check(json!({ "profile": "twincat" }))["ok"], true);

    // A file that cannot be used stops the tool.
    fs::write(&file, "profile = \"nothing\"").unwrap();
    assert_every_tool_refuses(input.with_access(Some(&disk.access)), "P6014");
}
