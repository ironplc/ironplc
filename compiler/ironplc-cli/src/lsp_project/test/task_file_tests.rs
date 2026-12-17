//! The language server's reading of a TwinCAT project's task files
//! (`specs/design/twincat-task-files.md`).

use std::fs;

use super::*;

/// A `.plcproj` that lists `MAIN.TcPOU` and `PlcTask.TcTTO`.
const PLCPROJ: &str = r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
    <Compile Include="PlcTask.TcTTO" />
    <Compile Include="MAIN.TcPOU" />
  </ItemGroup>
</Project>"#;

/// A task file for `PlcTask` whose cycle time is `cycle_time`.
fn task_file(cycle_time: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <Task Name="PlcTask" Id="{{00000000-0000-0000-0000-000000000000}}">
    <CycleTime>{cycle_time}</CycleTime>
    <Priority>20</Priority>
    <PouCall>
      <Name>MAIN</Name>
    </PouCall>
  </Task>
</TcPlcObject>"#
    )
}

/// REQ-TTF-cli-001: The language server reports a problem in a task file
/// that its project lists at the task file, as the CLI does.
#[spec_test(REQ_TTF_cli_001)]
fn cli_spec_req_ttf_001_language_server_reports_task_file_problem_at_task_file() {
    let dir = tempfile::TempDir::new().unwrap();
    fs::write(dir.path().join("Plc.plcproj"), PLCPROJ).unwrap();
    fs::write(dir.path().join("MAIN.TcPOU"), tcpou("MAIN", "x := x + 1;")).unwrap();
    let task = dir.path().join("PlcTask.TcTTO");
    fs::write(&task, task_file("10000")).unwrap();

    let mut proj = new_empty_project();
    proj.initialize_many(&[workspace_folder(dir.path())]);

    // The project, task file included, is clean.
    let diagnostics = proj.semantic_all();
    assert!(diagnostics.is_empty(), "unexpected: {diagnostics:?}");

    // A problem in the task file is reported at the task file.
    proj.change_text_document(&file_uri(&task), task_file("soon"));
    let diagnostics = proj.semantic_all();
    assert_eq!(diagnostics.len(), 1, "unexpected: {diagnostics:?}");
    let reported = &diagnostics[&super::super::UriKey::from_uri(&file_uri(&task))];
    assert_eq!(reported.len(), 1);
    assert_eq!(
        reported[0].code,
        Some(lsp_types::NumberOrString::String("P0009".to_string()))
    );
}
