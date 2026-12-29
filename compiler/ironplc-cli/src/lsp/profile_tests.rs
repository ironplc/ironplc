//! Tests that the language server selects the profile, the dialect and the
//! base set from its initialization options.

use lsp_types::{ClientCapabilities, InitializeParams, WorkDoneProgressParams};

use ironplc_parser::options::{BaseSetName, CompilerOptions, FTrigFirstCall};

use super::extract_compiler_options;

#[allow(deprecated)]
fn options_from(init: serde_json::Value) -> CompilerOptions {
    extract_compiler_options(&InitializeParams {
        process_id: None,
        root_path: None,
        root_uri: None,
        initialization_options: Some(init),
        capabilities: ClientCapabilities::default(),
        trace: None,
        workspace_folders: None,
        client_info: None,
        locale: None,
        work_done_progress_params: WorkDoneProgressParams {
            work_done_token: None,
        },
    })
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
