//! Tests that the language server selects the profile, the dialect and the
//! base set from its initialization options.

use std::path::{Path, PathBuf};

use ironplc_dsl::core::FileId;
use lsp_server::{Connection, Message, Notification, Request};

use ironplc_parser::options::{BaseSetName, CompilerOptions, FTrigFirstCall};

use super::{extract_compiler_options, start_with_connection};
use crate::lsp_libraries::tests::params_with;
use crate::lsp_profile::selected_profile;
use crate::lsp_uri::UriKey;
use crate::test_helpers::resource_path;

fn options_from(init: serde_json::Value) -> CompilerOptions {
    let params = params_with(init);
    extract_compiler_options(&params, selected_profile(&params, &[]).profile)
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

/// A solution whose `MAIN` calls `BOOL_TO_STRING`, which only TwinCAT's base
/// set declares.
fn solution() -> PathBuf {
    resource_path("twincat_builtins_solution")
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

fn main_pou() -> PathBuf {
    solution().join("ConveyorSolution/PlcConveyor/POUs/MAIN.TcPOU")
}

#[test]
fn start_when_twincat_folder_and_no_profile_then_checked_as_twincat() {
    let (profile, messages) =
        open_editor(&solution(), &main_pou(), serde_json::json!({"profile": ""}));

    assert_eq!(profile["profile"], "twincat");
    assert_eq!(profile["source"], "project");
    assert!(messages.is_empty(), "{messages:?}");
}

#[test]
fn start_when_twincat_folder_and_iec_profile_then_checked_as_iec() {
    let (profile, messages) = open_editor(
        &solution(),
        &main_pou(),
        serde_json::json!({"profile": "iec61131-3-ed2"}),
    );

    assert_eq!(profile["profile"], "iec61131-3-ed2");
    assert_eq!(profile["source"], "given");
    assert!(!messages.is_empty());
}

/// A project loaded after the server started decides the profile too.
#[test]
fn open_when_manifest_loads_project_then_checked_as_twincat() {
    let folder = tempfile::TempDir::new().unwrap();
    let manifest = std::fs::read_dir(solution())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|extension| extension == "sln"))
        .unwrap();

    let (profile, messages) = open_editor(folder.path(), &manifest, serde_json::json!({}));

    assert_eq!(profile["profile"], "twincat");
    assert_eq!(profile["source"], "project");
    // The empty folder itself is reported when the server starts.
    assert!(
        !messages.iter().any(|m| m.contains("BOOL_TO_STRING")),
        "{messages:?}"
    );
}
