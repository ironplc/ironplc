//! What the language server tells the editor about the project it loads
//! (`specs/design/twincat-project-discovery.md`).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use ironplc_problems::Problem;
use ironplc_project::FileBackedProject;
use lsp_types::notification::{DidChangeTextDocument, DidOpenTextDocument};
use lsp_types::{
    DidChangeTextDocumentParams, DidOpenTextDocumentParams, NumberOrString,
    PublishDiagnosticsParams, TextDocumentContentChangeEvent, TextDocumentItem, Uri,
    VersionedTextDocumentIdentifier, WorkspaceFolder,
};
use spec_test_macro::spec_test;
use tempfile::TempDir;

use super::test::TestServer;
use crate::lsp_uri::{to_path_buf, UriKey};

/// A `.plcproj` that lists `MAIN.TcPOU`, `extra` included in its items.
fn plcproj(extra: &str) -> String {
    format!(
        r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="MAIN.TcPOU" />
    {extra}
  </ItemGroup>
</Project>"#
    )
}

/// A reference to a library IronPLC does not bundle.
const MISSING_LIBRARY: &str = r#"<PlaceholderReference Include="NotBundled">
      <DefaultResolution>NotBundled, * (Vendor)</DefaultResolution>
      <Namespace>NotBundled</Namespace>
    </PlaceholderReference>"#;

const MAIN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <POU Name="MAIN" Id="{00000000-0000-0000-0000-000000000000}" SpecialFunc="None">
    <Declaration><![CDATA[PROGRAM MAIN
VAR
    x : INT;
END_VAR]]></Declaration>
    <Implementation>
      <ST><![CDATA[x := x + 1;]]></ST>
    </Implementation>
  </POU>
</TcPlcObject>"#;

/// A solution naming a TwinCAT project that is not on disk.
const BROKEN_SLN: &str = r#"Microsoft Visual Studio Solution File, Format Version 12.00
Project("{B1E792BE-AA5F-4E3C-8C82-674BF9C0715B}") = "Main", "Main\Main.tsproj", "{9406D69C-EBA9-4591-A513-578A75D14426}"
EndProject
"#;

/// A folder holding `Plc.plcproj`, with `extra` items, and `MAIN.TcPOU`.
fn project_folder(extra: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("Plc.plcproj"), plcproj(extra)).unwrap();
    fs::write(dir.path().join("MAIN.TcPOU"), MAIN).unwrap();
    dir
}

/// The `file://` URI of `path`, as the server spells it.
fn file_uri(path: &Path) -> Uri {
    let file_id = ironplc_dsl::core::FileId::from_path(path);
    UriKey::from_file_id(&file_id).unwrap().to_uri()
}

/// A server whose client opened the folder at `path`.
fn server_with_folder(path: &Path) -> TestServer {
    TestServer::with_folders(
        Box::new(FileBackedProject::default()),
        Some(vec![WorkspaceFolder {
            uri: file_uri(path),
            name: "folder".to_string(),
        }]),
    )
}

/// Opens the document at `path`, sending `text` as the editor's text.
fn open(server: &mut TestServer, path: &Path, text: &str) {
    server.send_notification::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: file_uri(path),
            language_id: "any".to_string(),
            version: 1,
            text: text.to_string(),
        },
    });
}

/// The status the server gives the file at `path`.
fn file_status(server: &mut TestServer, path: &Path) -> serde_json::Value {
    let params = serde_json::json!({ "uri": file_uri(path).as_str() });
    let id = server.send_raw_request("ironplc/fileStatus", params);
    server.receive_response(id)
}

fn codes(published: &PublishDiagnosticsParams) -> Vec<NumberOrString> {
    published
        .diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.code.clone())
        .collect()
}

fn code(problem: Problem) -> NumberOrString {
    NumberOrString::String(problem.code().to_string())
}

/// REQ-TPD-cli-002: The server says whether it checks a file.
#[spec_test(REQ_TPD_cli_002)]
fn cli_spec_req_tpd_002_file_status_says_whether_file_is_checked() {
    let dir = project_folder("");
    let mut server = server_with_folder(dir.path());

    let listed = file_status(&mut server, &dir.path().join("MAIN.TcPOU"));
    assert_eq!(listed["status"], "checked");
    let unlisted = file_status(&mut server, &dir.path().join("Stale.TcPOU"));
    assert_eq!(unlisted["status"], "outsideProject");
    let read_directly = file_status(&mut server, &dir.path().join("main.st"));
    assert_eq!(read_directly["status"], "checked");
}

/// REQ-TPD-cli-009: A file of the loaded project is compiled with it, one that
/// belongs to another project is not compiled, and any other is on its own.
#[spec_test(REQ_TPD_cli_009)]
fn cli_spec_req_tpd_009_compile_paths_name_project_of_file() {
    let dir = project_folder("");
    let manifest = dir.path().join("Plc.plcproj");
    let main = dir.path().join("MAIN.TcPOU");
    let mut from_folder = server_with_folder(dir.path());
    let mut from_manifest = TestServer::new(Box::new(FileBackedProject::default()));
    open(&mut from_manifest, &manifest, "");
    from_manifest.receive_publishes(1);

    let compiles = |server: &mut TestServer, file: &Path, expected: &[&Path]| {
        let params = serde_json::json!({ "uri": file_uri(file).as_str() });
        let id = server.send_raw_request("ironplc/compilePaths", params);
        let answer: serde_json::Value = server.receive_response(id);
        // The server spells a Windows drive letter as VS Code does.
        let expected: Vec<_> = expected
            .iter()
            .map(|path| to_path_buf(&file_uri(path)).unwrap())
            .collect();
        assert_eq!(answer, serde_json::json!({ "paths": expected }));
    };

    compiles(&mut from_folder, &main, &[dir.path()]);
    compiles(&mut from_manifest, &main, &[&manifest]);
    compiles(&mut from_folder, &dir.path().join("Stale.TcPOU"), &[]);
    let alone = dir.path().join("main.st");
    compiles(&mut from_folder, &alone, &[&alone]);
}

/// REQ-TPD-cli-003: A problem found while loading is reported on the manifest
/// it concerns, and is still reported after a document changes.
#[spec_test(REQ_TPD_cli_003)]
fn cli_spec_req_tpd_003_load_problem_reported_on_manifest_until_loaded_again() {
    let dir = project_folder(MISSING_LIBRARY);
    let manifest = UriKey::from_uri(&file_uri(&dir.path().join("Plc.plcproj")));
    let main = file_uri(&dir.path().join("MAIN.TcPOU"));
    let mut server = server_with_folder(dir.path());

    let published = server.receive_publishes(1);
    assert_eq!(
        codes(&published[&manifest]),
        [code(Problem::TwinCatLibraryNotFound)]
    );

    server.send_notification::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: main.clone(),
            version: 2,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: MAIN.replace("x + 1", "x + 2"),
        }],
    });
    let published = server.receive_publishes(2);
    assert_eq!(
        codes(&published[&manifest]),
        [code(Problem::TwinCatLibraryNotFound)]
    );
    assert!(published[&UriKey::from_uri(&main)].diagnostics.is_empty());
}

/// REQ-TPD-cli-004: The server publishes the problems of the project it
/// loaded, in its manifests and its sources, before any document is opened.
#[spec_test(REQ_TPD_cli_004)]
fn cli_spec_req_tpd_004_problems_published_at_start() {
    let dir = project_folder(r#"<Compile Include="Missing.TcPOU" />"#);
    fs::write(
        dir.path().join("MAIN.TcPOU"),
        MAIN.replace("x + 1;", "undeclared;"),
    )
    .unwrap();
    let mut server = server_with_folder(dir.path());

    let published = server.receive_publishes(2);

    let manifest = UriKey::from_uri(&file_uri(&dir.path().join("Plc.plcproj")));
    assert_eq!(
        codes(&published[&manifest]),
        [code(Problem::TwinCatProjectFileNotFound)]
    );
    let main = UriKey::from_uri(&file_uri(&dir.path().join("MAIN.TcPOU")));
    assert_eq!(codes(&published[&main]), [code(Problem::VariableUndefined)]);
}

/// REQ-TPD-cli-005: Opening a manifest loads its project when no source file
/// is loaded, and changes nothing when one is.
#[spec_test(REQ_TPD_cli_005)]
fn cli_spec_req_tpd_005_opening_manifest_loads_project_when_none_loaded() {
    let first = project_folder(MISSING_LIBRARY);
    let second = project_folder("");
    let first_main = first.path().join("MAIN.TcPOU");
    let first_manifest = first.path().join("Plc.plcproj");
    let second_manifest = second.path().join("Plc.plcproj");
    let mut server = TestServer::new(Box::new(FileBackedProject::default()));

    let status = file_status(&mut server, &first_main);
    assert_eq!(status["status"], "noProject");

    open(&mut server, &first_manifest, "");
    let published = server.receive_publishes(1);
    let key = UriKey::from_uri(&file_uri(&first_manifest));
    assert_eq!(
        codes(&published[&key]),
        [code(Problem::TwinCatLibraryNotFound)]
    );

    // The second manifest is not loaded, so the first project stays.
    open(&mut server, &second_manifest, "");
    let published = server.receive_publishes(2);
    assert_eq!(
        codes(&published[&key]),
        [code(Problem::TwinCatLibraryNotFound)]
    );
    let status = file_status(&mut server, &first_main);
    assert_eq!(status["status"], "checked");
}

#[test]
fn start_when_solution_in_folder_does_not_resolve_then_reports_why() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("Solution.sln"), BROKEN_SLN).unwrap();
    let mut server = server_with_folder(dir.path());

    let published = server.receive_publishes(1);

    assert_unresolvable(&published, dir.path());
}

#[test]
fn did_open_when_solution_does_not_resolve_then_reports_why() {
    let dir = TempDir::new().unwrap();
    let sln = dir.path().join("Solution.sln");
    fs::write(&sln, BROKEN_SLN).unwrap();
    let mut server = TestServer::new(Box::new(FileBackedProject::default()));

    open(&mut server, &sln, BROKEN_SLN);
    let published = server.receive_publishes(1);

    assert_unresolvable(&published, dir.path());
}

/// Asserts that P6012 is reported on `Solution.sln` in `dir`.
fn assert_unresolvable(published: &HashMap<UriKey, PublishDiagnosticsParams>, dir: &Path) {
    let key = UriKey::from_uri(&file_uri(&dir.join("Solution.sln")));
    assert_eq!(
        codes(&published[&key]),
        [code(Problem::TwinCatProjectUnresolvable)]
    );
}

#[test]
fn did_change_when_manifest_then_not_read_as_source() {
    let mut server = TestServer::new(Box::new(FileBackedProject::default()));
    let uri = file_uri(Path::new("/localhost/Solution.sln"));

    server.send_notification::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: uri.clone(),
            version: 2,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: BROKEN_SLN.to_string(),
        }],
    });

    let published = server.receive_publishes(1);
    assert!(published[&UriKey::from_uri(&uri)].diagnostics.is_empty());
}
