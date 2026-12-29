//! The language server's own requests, which the Language Server Protocol
//! does not define: `ironplc/disassemble`; `ironplc/fileStatus`, which says
//! whether a file is checked; `ironplc/profile`, which says which profile the
//! project is checked with; and `ironplc/run`, `ironplc/step` and
//! `ironplc/stop`, which run a program for the VS Code extension.

use std::str::FromStr;

use ironplc_project::disassemble::disassemble_file;
use lsp_server::{Request, Response};
use lsp_types::Uri;
use serde_json::{json, Value};

use crate::lsp_project::LspProject;
use crate::lsp_runner::RunResult;
use crate::lsp_uri::to_path_buf;

/// Answers `request`, or returns `None` when it is not one of the language
/// server's own.
pub(crate) fn respond(project: &mut LspProject, request: &Request) -> Option<Response> {
    let id = request.id.clone();
    let params = &request.params;
    let response = match request.method.as_str() {
        "ironplc/disassemble" => Response::new_ok(id, disassemble(params)),
        "ironplc/fileStatus" => Response::new_ok(id, file_status(project, params)),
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
    let uri = Uri::from_str(params["uri"].as_str().unwrap_or(""));
    match uri.map_err(|_| ()).and_then(|uri| to_path_buf(&uri)) {
        Ok(path) => disassemble_file(&path),
        Err(()) => json!({"error": "Invalid URI"}),
    }
}

/// Whether the language server checks the file that `uri` names
/// (`REQ-TPD-cli-002`).
fn file_status(project: &LspProject, params: &Value) -> Value {
    match Uri::from_str(params["uri"].as_str().unwrap_or("")) {
        Ok(uri) => json!({"status": project.file_status(&uri).as_str()}),
        Err(_) => json!({"error": "Invalid URI"}),
    }
}

/// The profile the project is checked with, and what chose it
/// (`REQ-TPD-cli-007`).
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lsp_project::NewProject;
    use ironplc_parser::options::{CompilerOptions, Profile};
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
    fn respond_when_file_status_uri_invalid_then_answer_holds_error() {
        let response = respond_to("ironplc/fileStatus", json!({"uri": "not a uri"})).unwrap();

        assert_eq!(
            response.response_result.unwrap(),
            json!({"error": "Invalid URI"})
        );
    }

    #[test]
    fn respond_when_file_status_and_no_project_then_no_project() {
        let uri = "file:///localhost/MAIN.TcPOU";
        let response = respond_to("ironplc/fileStatus", json!({"uri": uri})).unwrap();

        assert_eq!(
            response.response_result.unwrap(),
            json!({"status": "noProject"})
        );
    }

    #[test]
    fn respond_when_disassemble_uri_invalid_then_answer_holds_error() {
        let response = respond_to("ironplc/disassemble", json!({"uri": "not a uri"})).unwrap();

        assert_eq!(
            response.response_result.unwrap(),
            json!({"error": "Invalid URI"})
        );
    }

    /// REQ-TPD-cli-007: `ironplc/profile` says which profile the project is
    /// checked with, and what chose it.
    #[spec_test(REQ_TPD_cli_007)]
    fn cli_spec_req_tpd_007_profile_request_answers_profile_and_source() {
        for (source, name) in [
            (ProfileSource::Given, "given"),
            (ProfileSource::Project, "project"),
            (ProfileSource::Default, "default"),
        ] {
            let mut project = LspProject::with_factory(Box::new(move |_| NewProject {
                project: Box::new(FileBackedProject::default()),
                compiler_options: CompilerOptions::from_profile(Profile::TwinCat),
                selected_profile: SelectedProfile {
                    profile: Profile::TwinCat,
                    source,
                },
            }));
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

    /// VS Code percent-encodes the URI it sends, so a folder with a space in
    /// its name arrives as `my%20plc`, and the drive `C:` as `c%3A`.
    #[test]
    fn respond_when_disassemble_uri_percent_encoded_then_reads_file() {
        let dir = tempfile::TempDir::new().unwrap();
        let folder = dir.path().join("my plc");
        std::fs::create_dir(&folder).unwrap();
        let file = std::fs::File::create(folder.join("a.iplc")).unwrap();
        ironplc_container::ContainerBuilder::new()
            .num_variables(1)
            .add_i32_constant(42)
            .build()
            .write_to(&mut std::io::BufWriter::new(file))
            .unwrap();
        let base = dir.path().display().to_string().replace('\\', "/");
        let base = base.trim_start_matches('/').replace(':', "%3A");

        let response = respond_to(
            "ironplc/disassemble",
            json!({"uri": format!("file:///{base}/my%20plc/a.iplc")}),
        )
        .unwrap();

        let result = response.response_result.unwrap();
        assert_eq!(result["constants"][0]["value"], "42", "{result}");
    }
}
