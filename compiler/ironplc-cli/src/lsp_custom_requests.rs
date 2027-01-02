//! The language server's own requests, which the Language Server Protocol
//! does not define: `ironplc/disassemble`; `ironplc/fileStatus`, which says
//! whether a file is checked; `ironplc/compilePaths`, which says what to
//! compile to run a file; `ironplc/profile`, which says which profile the
//! project is checked with; `ironplc/run`, `ironplc/step` and `ironplc/stop`,
//! which run a program for the VS Code extension; and `ironplc/variableList`
//! and `ironplc/variableHistory`, which show it.

use std::str::FromStr;

use ironplc_cli_support::variable_history::VariableHistoryArguments;
use ironplc_dsl::core::FileId;
use ironplc_project::disassemble::disassemble_file;
use lsp_server::{ErrorCode, Request, RequestId, Response};
use lsp_types::Uri;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::lsp_project::LspProject;
use crate::lsp_runner::{RunResult, VmRunner, NO_PROGRAM};
use crate::lsp_uri::{to_path_buf, UriKey};

/// Answers `request`, or returns `None` when it is not one of the language
/// server's own.
pub(crate) fn respond(project: &mut LspProject, request: &Request) -> Option<Response> {
    let id = request.id.clone();
    let params = &request.params;
    let response = match request.method.as_str() {
        "ironplc/disassemble" => Response::new_ok(id, disassemble(params)),
        "ironplc/compilePaths" => Response::new_ok(id, compile_paths(project, params)),
        "ironplc/fileStatus" => Response::new_ok(id, file_status(project, params)),
        "ironplc/profile" => Response::new_ok(id, profile(project)),
        "ironplc/run" => Response::new_ok(id, run(project, params)),
        "ironplc/step" => Response::new_ok(id, step(project, params)),
        "ironplc/stop" => Response::new_ok(id, project.run_stop()),
        "ironplc/variableList" => show(project, id, VmRunner::variable_list),
        "ironplc/variableHistory" => match VariableHistoryArguments::deserialize(params) {
            Ok(arguments) => show(project, id, |runner| runner.variable_history(&arguments)),
            Err(error) => Response::new_err(id, ErrorCode::InvalidParams as i32, error.to_string()),
        },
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

/// What to compile to run the code of the file that `uri` names
/// (`REQ-TPD-cli-009`).
fn compile_paths(project: &LspProject, params: &Value) -> Value {
    match Uri::from_str(params["uri"].as_str().unwrap_or("")) {
        Ok(uri) => json!({"paths": project.compile_paths(&uri)}),
        Err(_) => json!({"error": "Invalid URI"}),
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
    let configuration_file = project
        .configuration_file()
        .and_then(|file| UriKey::from_file_id(&FileId::from_path(file)))
        .map(|key| key.to_uri().as_str().to_string());
    json!({
        "profile": selected.profile.cli_name(),
        "displayName": selected.profile.display_name(),
        "source": selected.source.as_str(),
        "configurationFile": configuration_file,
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

/// Answers the request `id` with what `answer` gives of the loaded program, or
/// with an error when none is loaded.
fn show<T: Serialize>(
    project: &LspProject,
    id: RequestId,
    answer: impl FnOnce(&VmRunner) -> T,
) -> Response {
    match project.runner() {
        Some(runner) => Response::new_ok(id, answer(runner)),
        None => Response::new_err(id, ErrorCode::RequestFailed as i32, NO_PROGRAM.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lsp_project::NewProject;
    use ironplc_container::test_support::steel_thread_single_function_container;
    use ironplc_container::{Container, ContainerBuilder};
    use ironplc_parser::options::{CompilerOptions, Profile};
    use ironplc_project::FileBackedProject;
    use ironplc_sources::discovery::{ProfileSource, SelectedProfile};
    use ironplc_test::read_shared_resource;
    use rstest::rstest;
    use spec_test_macro::spec_test;
    use std::path::PathBuf;

    /// Divides by zero in its third scan.
    const FAULTING_PROGRAM: &str = "
PROGRAM main
  VAR
    n : DINT;
    q : DINT;
  END_VAR
  n := n + 1;
  q := 10 / (3 - n);
END_PROGRAM
";

    fn empty_project() -> LspProject {
        LspProject::new(Box::new(FileBackedProject::default()))
    }

    /// The answer to one request, sent to a server with an empty project.
    fn respond_to(method: &str, params: Value) -> Option<Response> {
        send(&mut empty_project(), method, params)
    }

    fn send(project: &mut LspProject, method: &str, params: Value) -> Option<Response> {
        let request = Request::new(1.into(), method.to_string(), params);
        respond(project, &request)
    }

    /// The body of the answer to a request that succeeds.
    fn body(project: &mut LspProject, method: &str, params: Value) -> Value {
        let response = send(project, method, params).unwrap();
        response.response_result.unwrap()
    }

    /// The code and the message of the error that answers a request.
    fn error(project: &mut LspProject, method: &str, params: Value) -> (i32, String) {
        let response = send(project, method, params).unwrap();
        let error = response.response_result.unwrap_err();
        (error.code, error.message)
    }

    /// A server that runs `source`, after a request for each of `steps` scans.
    fn run_and_step(source: &str, steps: &[u32]) -> LspProject {
        let mut project = empty_project();
        body(&mut project, "ironplc/run", json!({ "source": source }));
        for scans in steps {
            body(&mut project, "ironplc/step", json!({ "scans": scans }));
        }
        project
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
            (ProfileSource::Configuration, "configuration"),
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
                configuration_file: Some(PathBuf::from("/plc/ironplc.toml")),
                diagnostics: vec![],
            }));
            let request = Request::new(1.into(), "ironplc/profile".to_string(), json!({}));

            let response = respond(&mut project, &request).unwrap();

            assert_eq!(
                response.response_result.unwrap(),
                json!({
                    "profile": "twincat",
                    "displayName": "Beckhoff TwinCAT 3",
                    "source": name,
                    "configurationFile": "file:///plc/ironplc.toml",
                })
            );
        }
    }

    fn examples() -> Value {
        serde_json::from_str(&read_shared_resource("variable_history.json")).unwrap()
    }

    /// The examples have the values of every scan, and ask for a variable that
    /// the program does not have.
    #[spec_test(REQ_VH_cli_001)]
    #[spec_test(REQ_VH_cli_006)]
    #[rstest]
    #[case::one_request(&[5])]
    #[case::several_requests(&[1, 3, 1])]
    fn respond_when_five_scans_then_same_as_examples(#[case] steps: &[u32]) {
        let examples = examples();
        let mut project = run_and_step(&read_shared_resource("variable_history.st"), steps);

        let list = body(&mut project, "ironplc/variableList", Value::Null);
        assert_eq!(list, examples["variableList"]);
        let arguments = examples["variableHistoryArguments"].clone();
        let history = body(&mut project, "ironplc/variableHistory", arguments);
        assert_eq!(history, examples["variableHistory"]);
    }

    /// A scan that faults is not recorded, and the values are those at the
    /// fault.
    #[spec_test(REQ_VH_cli_002)]
    fn respond_when_program_faulted_then_values_at_fault() {
        let mut project = run_and_step(FAULTING_PROGRAM, &[3]);

        let list = body(&mut project, "ironplc/variableList", Value::Null);
        assert_eq!(list["variables"].as_array().unwrap().len(), 2);
        let arguments = json!({ "evaluateNames": ["n"], "after": 1 });
        let history = body(&mut project, "ironplc/variableHistory", arguments);
        assert_eq!(
            history,
            json!({ "historyId": 1, "firstScan": 0, "scans": [[2, 100.0]],
              "variables": [
                { "evaluateName": "n", "value": "3",
                  "points": [{ "scan": 2, "number": 2.0, "text": "2" }],
                  "current": 3.0 } ] })
        );
    }

    #[spec_test(REQ_VH_cli_002)]
    fn respond_when_no_program_loaded_then_error() {
        let no_program = (ErrorCode::RequestFailed as i32, NO_PROGRAM.to_string());
        let arguments = json!({ "evaluateNames": [] });

        let mut project = empty_project();
        let list = error(&mut project, "ironplc/variableList", Value::Null);
        assert_eq!(list, no_program);

        let mut project = run_and_step(FAULTING_PROGRAM, &[1]);
        body(&mut project, "ironplc/stop", Value::Null);
        let history = error(&mut project, "ironplc/variableHistory", arguments);
        assert_eq!(history, no_program);
    }

    #[spec_test(REQ_VH_cli_003)]
    fn respond_when_run_again_then_new_history_with_initial_values() {
        let mut project = run_and_step(FAULTING_PROGRAM, &[2]);
        let source = json!({ "source": FAULTING_PROGRAM });
        body(&mut project, "ironplc/stop", Value::Null);
        body(&mut project, "ironplc/run", source);

        let arguments = json!({ "evaluateNames": [] });
        let history = body(&mut project, "ironplc/variableHistory", arguments);
        assert_eq!(
            history,
            json!({ "historyId": 2, "firstScan": 0, "scans": [[0, 0.0]], "variables": [] })
        );
    }

    #[spec_test(REQ_VH_cli_007)]
    fn respond_when_run_step_and_stop_then_answers_hold_no_variables() {
        let mut project = empty_project();
        let source = json!({ "source": FAULTING_PROGRAM });
        let succeeded = json!({ "ok": true });

        assert_eq!(body(&mut project, "ironplc/run", source), succeeded);
        let step = body(&mut project, "ironplc/step", json!({ "scans": 2 }));
        assert_eq!(step, succeeded);
        assert_eq!(body(&mut project, "ironplc/stop", Value::Null), succeeded);
    }

    #[test]
    fn respond_when_arguments_invalid_then_error() {
        let mut project = run_and_step(FAULTING_PROGRAM, &[]);
        let (code, message) = error(&mut project, "ironplc/variableHistory", json!({}));

        assert_eq!(code, ErrorCode::InvalidParams as i32);
        assert!(message.contains("evaluateNames"), "{message}");
    }

    /// The answer to `ironplc/disassemble` for a file that holds `container`.
    ///
    /// VS Code percent-encodes the URI it sends, so the folder of the file,
    /// which has a space in its name, arrives as `my%20plc`, and the drive
    /// `C:` as `c%3A`.
    fn disassembly_of(container: &Container) -> Value {
        let dir = tempfile::TempDir::new().unwrap();
        let folder = dir.path().join("my plc");
        std::fs::create_dir(&folder).unwrap();
        let file = std::fs::File::create(folder.join("a.iplc")).unwrap();
        container
            .write_to(&mut std::io::BufWriter::new(file))
            .unwrap();
        let base = dir.path().display().to_string().replace('\\', "/");
        let base = base.trim_start_matches('/').replace(':', "%3A");

        let uri = format!("file:///{base}/my%20plc/a.iplc");
        body(
            &mut empty_project(),
            "ironplc/disassemble",
            json!({ "uri": uri }),
        )
    }

    #[test]
    fn respond_when_disassemble_uri_percent_encoded_then_reads_file() {
        let container = ContainerBuilder::new()
            .num_variables(1)
            .add_i32_constant(42)
            .build();

        let result = disassembly_of(&container);

        assert_eq!(result["constants"][0]["value"], "42", "{result}");
    }

    /// The test of the bytecode viewer in `integrations/vscode` renders the
    /// same example, and fails when the viewer reads a field that is not in it.
    #[test]
    fn respond_when_disassemble_then_same_as_example() {
        let example: Value =
            serde_json::from_str(&read_shared_resource("disassembly.json")).unwrap();

        let result = disassembly_of(&steel_thread_single_function_container());

        assert_eq!(result, example, "{result:#}");
    }
}
