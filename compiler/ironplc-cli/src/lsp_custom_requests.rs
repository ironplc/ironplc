//! The language server's own requests, which the Language Server Protocol
//! does not define: `ironplc/disassemble`; `ironplc/profile`, which says which
//! profile the project is checked with; and `ironplc/run`, `ironplc/step` and
//! `ironplc/stop`, which run a program for the VS Code extension.

use std::path::Path;
use std::str::FromStr;

use ironplc_project::disassemble::disassemble_file;
use lsp_server::{Request, Response};
use lsp_types::Uri;
use serde_json::{json, Value};

use crate::lsp_project::LspProject;
use crate::lsp_runner::RunResult;

/// Answers `request`, or returns `None` when it is not one of the language
/// server's own.
pub(crate) fn respond(project: &mut LspProject, request: &Request) -> Option<Response> {
    let id = request.id.clone();
    let params = &request.params;
    let response = match request.method.as_str() {
        "ironplc/disassemble" => Response::new_ok(id, disassemble(params)),
        "ironplc/profile" => Response::new_ok(id, profile(project)),
        "ironplc/run" => Response::new_ok(id, run(project, params)),
        "ironplc/step" => Response::new_ok(id, step(project, params)),
        "ironplc/stop" => Response::new_ok(id, project.run_stop()),
        _ => return None,
    };
    Some(response)
}

/// Disassembles the `.iplc` file that `uri` names.
fn disassemble(params: &Value) -> Value {
    match Uri::from_str(params["uri"].as_str().unwrap_or("")) {
        Ok(uri) => disassemble_file(Path::new(&uri_to_file_path(&uri))),
        Err(_) => json!({"error": "Invalid URI"}),
    }
}

/// The profile the project is checked with, and what chose it
/// (`REQ-TPD-cli-003`).
fn profile(project: &LspProject) -> Value {
    let selected = project.selected_profile();
    json!({
        "profile": selected.profile.cli_name(),
        "displayName": selected.profile.display_name(),
        "source": selected.source.as_str(),
    })
}

/// Compiles `source` and loads it, without running a scan.
fn run(project: &mut LspProject, params: &Value) -> RunResult {
    let source = params["source"].as_str().unwrap_or("");
    let cycle_time_us = params["cycleTimeUs"].as_u64().unwrap_or(100_000);
    project.run_load(source, cycle_time_us)
}

/// Runs `scans` scans of the loaded program.
fn step(project: &mut LspProject, params: &Value) -> RunResult {
    let scans = params["scans"].as_u64().unwrap_or(1) as u32;
    project.run_step(scans)
}

/// Converts a `file:` URI to a filesystem path string.
///
/// On Windows, file URIs have the form `file:///C:/path` where the URI path
/// component is `/C:/path`. This function strips the leading `/` so the
/// result is a valid Windows path like `C:/path`.
fn uri_to_file_path(uri: &Uri) -> String {
    let path = uri.path().as_str();
    // On Windows, strip the leading / before the drive letter (e.g. /C:/foo -> C:/foo)
    #[cfg(windows)]
    if path.len() >= 3 && path.as_bytes()[0] == b'/' && path.as_bytes()[2] == b':' {
        return path[1..].to_string();
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_parser::options::Profile;
    use ironplc_project::FileBackedProject;
    use ironplc_sources::discovery::{ProfileSource, SelectedProfile};
    use spec_test_macro::spec_test;

    /// The answer to one request, sent to a server with an empty project.
    fn respond_to(method: &str, params: Value) -> Option<Response> {
        let mut project = LspProject::new(Box::new(FileBackedProject::default()));
        let request = Request::new(1.into(), method.to_string(), params);
        respond(&mut project, &request)
    }

    #[test]
    fn respond_when_method_unknown_then_none() {
        assert!(respond_to("ironplc/unknown", json!({})).is_none());
    }

    #[test]
    fn respond_when_disassemble_uri_invalid_then_answer_holds_error() {
        let response = respond_to("ironplc/disassemble", json!({"uri": "not a uri"})).unwrap();

        assert_eq!(
            response.response_result.unwrap(),
            json!({"error": "Invalid URI"})
        );
    }

    /// REQ-TPD-cli-003: `ironplc/profile` says which profile the project is
    /// checked with, and what chose it.
    #[spec_test(REQ_TPD_cli_003)]
    fn cli_spec_req_tpd_003_profile_request_answers_profile_and_source() {
        for (source, name) in [
            (ProfileSource::Given, "given"),
            (ProfileSource::Project, "project"),
            (ProfileSource::Default, "default"),
        ] {
            let mut project = LspProject::new(Box::new(FileBackedProject::default()))
                .with_selected_profile(SelectedProfile {
                    profile: Profile::TwinCat,
                    source,
                });
            let request = Request::new(1.into(), "ironplc/profile".to_string(), json!({}));

            let response = respond(&mut project, &request).unwrap();

            assert_eq!(
                response.response_result.unwrap(),
                json!({
                    "profile": "twincat",
                    "displayName": "Beckhoff TwinCAT 3",
                    "source": name,
                })
            );
        }
    }
}
