//! Tests that the language server selects the profile, the dialect and the
//! base set from its initialization options.

use std::path::Path;

use ironplc_dsl::core::FileId;
use spec_test_macro::spec_test;
use tempfile::TempDir;

use lsp_server::{Connection, Message, Notification, Request};

use ironplc_parser::options::{BaseSetName, CompilerOptions, FTrigFirstCall};

use ironplc_sources::configuration::Configuration;

use super::{extract_compiler_options, start_with_connection};
use crate::lsp_libraries::tests::params_with;
use crate::lsp_profile::selected_profile;
use crate::lsp_uri::UriKey;
use crate::test_helpers::resource_path;

fn options_from(init: serde_json::Value) -> CompilerOptions {
    let params = params_with(init);
    extract_compiler_options(
        &params,
        &Configuration::default(),
        selected_profile(&params, None, &[]).profile,
    )
}

#[test]
fn extract_compiler_options_when_profile_then_selects_its_options() {
    let options = options_from(serde_json::json!({"profile": "twincat"}));

    assert_eq!(options.base_set, BaseSetName::TwinCat);
    assert!(options.allow_pointer_to);
    assert_eq!(options.policy_f_trig_first_call, FTrigFirstCall::NoEdge);
}

#[test]
fn extract_compiler_options_when_profile_and_empty_dialect_then_profile() {
    let options = options_from(serde_json::json!({"profile": "twincat", "dialect": ""}));

    assert_eq!(options.base_set, BaseSetName::TwinCat);
}

#[test]
fn extract_compiler_options_when_profile_and_dialect_then_dialect_replaces_only_flags() {
    let options = options_from(serde_json::json!({"profile": "twincat", "dialect": "codesys"}));

    assert!(options.allow_ref_to);
    assert_eq!(options.base_set, BaseSetName::TwinCat);
    assert_eq!(options.policy_f_trig_first_call, FTrigFirstCall::NoEdge);
}

#[test]
fn extract_compiler_options_when_base_set_then_replaces_profile_selection() {
    let options = options_from(serde_json::json!({"profile": "twincat", "baseSet": "codesys"}));

    assert_eq!(options.base_set, BaseSetName::Codesys);
    assert!(options.allow_pointer_to);
}

#[test]
fn extract_compiler_options_when_unknown_base_set_then_ignored() {
    let options =
        options_from(serde_json::json!({"profile": "twincat", "baseSet": "Tc2_Standard"}));

    assert_eq!(options.base_set, BaseSetName::TwinCat);
}

#[test]
fn extract_compiler_options_when_unknown_profile_then_default() {
    let options = options_from(serde_json::json!({"profile": "beckhoff"}));

    assert_eq!(options.base_set, BaseSetName::Iec61131_3Ed2);
}

/// A copy of a solution whose `MAIN` calls `BOOL_TO_STRING`, which only
/// TwinCAT's base set declares. A copy, because opening it writes to it.
fn solution() -> TempDir {
    let copy = TempDir::new().unwrap();
    copy_folder(&resource_path("twincat_builtins_solution"), copy.path());
    copy
}

fn copy_folder(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            std::fs::create_dir(&target).unwrap();
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Opens `folder` with the initialization options `options`, and then the
/// file `opened`. Returns the answer to `ironplc/profile`, and every
/// diagnostic's message.
fn open_editor(
    folder: &Path,
    opened: &Path,
    options: serde_json::Value,
) -> (serde_json::Value, Vec<String>) {
    let uri_of = |path: &Path| {
        let key = UriKey::from_file_id(&FileId::from_path(path)).unwrap();
        key.to_uri().as_str().to_string()
    };

    let (server, client) = Connection::memory();
    let thread = std::thread::spawn(|| start_with_connection(server, None));
    let request = |id: i32, method: &str, params: serde_json::Value| {
        let request = Request::new(id.into(), method.to_string(), params);
        client.sender.send(Message::Request(request)).unwrap();
    };
    let notify = |method: &str, params: serde_json::Value| {
        let notification = Notification::new(method.to_string(), params);
        client
            .sender
            .send(Message::Notification(notification))
            .unwrap();
    };
    request(
        1,
        "initialize",
        serde_json::json!({
            "capabilities": {},
            "initializationOptions": options,
            "workspaceFolders": [{"uri": uri_of(folder), "name": "folder"}],
        }),
    );
    notify("initialized", serde_json::json!({}));
    notify(
        "textDocument/didOpen",
        serde_json::json!({"textDocument": {
            "uri": uri_of(opened),
            "languageId": "twincat-pou",
            "version": 1,
            "text": std::fs::read_to_string(opened).unwrap(),
        }}),
    );
    request(2, "ironplc/profile", serde_json::json!(null));
    request(3, "shutdown", serde_json::json!(null));
    notify("exit", serde_json::json!(null));

    let mut profile = serde_json::Value::Null;
    let mut messages = Vec::new();
    for message in client.receiver.iter() {
        match message {
            Message::Response(response) if response.id == 2.into() => {
                profile = response.response_result.unwrap();
            }
            Message::Notification(published) => {
                for diagnostic in published.params["diagnostics"].as_array().unwrap() {
                    messages.push(diagnostic["message"].as_str().unwrap().to_string());
                }
            }
            _ => {}
        }
    }
    thread.join().unwrap().unwrap();
    (profile, messages)
}

const MAIN: &str = "ConveyorSolution/PlcConveyor/POUs/MAIN.TcPOU";

/// Opens `solution` and its `MAIN`.
fn open_solution(
    solution: &TempDir,
    options: serde_json::Value,
) -> (serde_json::Value, Vec<String>) {
    open_editor(solution.path(), &solution.path().join(MAIN), options)
}

/// REQ-PC-cli-002: Opening a TwinCAT project writes its configuration file,
/// and the project is checked with it.
#[spec_test(REQ_PC_cli_002)]
fn cli_spec_req_pc_002_opening_twincat_project_creates_configuration() {
    let solution = solution();

    let (profile, messages) = open_solution(&solution, serde_json::json!({}));

    assert!(messages.is_empty(), "{messages:?}");
    assert_eq!(profile["profile"], "twincat");
    assert_eq!(profile["source"], "configuration");
    let file = profile["configurationFile"].as_str().unwrap();
    assert!(file.ends_with("/ironplc.toml"), "{file}");
    assert!(solution.path().join("ironplc.toml").is_file());
}

#[test]
fn start_when_client_names_profile_then_no_configuration_created() {
    let solution = solution();

    let (profile, messages) =
        open_solution(&solution, serde_json::json!({"profile": "iec61131-3-ed2"}));

    assert_eq!(profile["profile"], "iec61131-3-ed2");
    assert_eq!(profile["source"], "given");
    assert!(!messages.is_empty());
    assert!(!solution.path().join("ironplc.toml").exists());
}

/// REQ-PC-cli-003: The project is checked with the options of its file, and a
/// file that cannot be used is reported.
#[spec_test(REQ_PC_cli_003)]
fn cli_spec_req_pc_003_language_server_uses_configuration() {
    let solution = solution();
    let file = solution.path().join("ironplc.toml");

    std::fs::write(&file, "profile = \"iec61131-3-ed2\"").unwrap();
    let (profile, messages) = open_solution(&solution, serde_json::json!({}));
    assert_eq!(profile["profile"], "iec61131-3-ed2");
    assert_eq!(profile["source"], "configuration");
    assert!(messages.iter().any(|m| m.contains("BOOL_TO_STRING")));

    std::fs::write(&file, "profile = \"beckhoff\"").unwrap();
    let (_, messages) = open_solution(&solution, serde_json::json!({}));
    assert!(
        messages.iter().any(|m| m.contains("beckhoff")),
        "{messages:?}"
    );
}

/// A project loaded after the server started decides the profile too.
#[test]
fn open_when_manifest_loads_project_then_checked_as_twincat() {
    let folder = TempDir::new().unwrap();
    let solution = solution();
    let manifest = solution.path().join("ConveyorSolution.sln");

    let (profile, messages) = open_editor(folder.path(), &manifest, serde_json::json!({}));

    assert_eq!(profile["profile"], "twincat");
    assert!(solution.path().join("ironplc.toml").is_file());
    assert!(!folder.path().join("ironplc.toml").exists());
    // The empty folder itself is reported when the server starts.
    assert!(
        !messages.iter().any(|m| m.contains("BOOL_TO_STRING")),
        "{messages:?}"
    );
}
