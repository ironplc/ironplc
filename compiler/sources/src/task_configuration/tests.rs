//! Tests for gathering a project's task files into one configuration.

use ironplc_dsl::common::{Library, LibraryElementKind};
use ironplc_dsl::configuration::{ConfigurationDeclaration, ResourceDeclaration};
use ironplc_dsl::core::FileId;
use spec_test_macro::spec_test;

use super::is_task_file;
use crate::SourceProject;

const MAIN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <POU Name="MAIN" Id="{00000000-0000-0000-0000-000000000001}" SpecialFunc="None">
    <Declaration><![CDATA[PROGRAM MAIN
VAR
    x : INT;
END_VAR]]></Declaration>
    <Implementation>
      <ST><![CDATA[x := x + 1;]]></ST>
    </Implementation>
  </POU>
</TcPlcObject>"#;

/// A task file for the task `name` that calls each of `calls`.
fn task_file(name: &str, cycle_time: u32, priority: u32, calls: &[&str]) -> String {
    let calls: String = calls
        .iter()
        .map(|call| format!("<PouCall><Name>{call}</Name></PouCall>"))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <Task Name="{name}" Id="{{00000000-0000-0000-0000-000000000002}}">
    <CycleTime>{cycle_time}</CycleTime>
    <Priority>{priority}</Priority>
    {calls}
  </Task>
</TcPlcObject>"#
    )
}

/// Adds `files` to `project` as the files of the project `name`, in the
/// order its manifest lists them.
fn add_project(project: &mut SourceProject, name: &str, files: &[(&str, String)]) {
    for (file, content) in files {
        let file_id = FileId::from_string(file);
        project.add_source(file_id.clone(), content.clone());
        project.set_file_project(file_id, name);
    }
    project.set_project_manifest(name, FileId::from_string(&format!("{name}.plcproj")));
}

fn configurations(library: &Library) -> Vec<&ConfigurationDeclaration> {
    library
        .elements
        .iter()
        .filter_map(|element| match element {
            LibraryElementKind::ConfigurationDeclaration(configuration) => Some(configuration),
            _ => None,
        })
        .collect()
}

/// Every configuration among the libraries of `project`.
fn all_configurations(project: &mut SourceProject) -> Vec<ConfigurationDeclaration> {
    let libraries = project.libraries();
    assert!(
        libraries.diagnostics.is_empty(),
        "{:?}",
        libraries.diagnostics
    );
    libraries.all().flat_map(configurations).cloned().collect()
}

fn only_resource(configuration: &ConfigurationDeclaration) -> &ResourceDeclaration {
    match configuration.resource_decl.as_slice() {
        [resource] => resource,
        other => panic!("expected one resource, found {other:?}"),
    }
}

fn task_names(resource: &ResourceDeclaration) -> Vec<&str> {
    resource
        .tasks
        .iter()
        .map(|task| task.name.original().as_str())
        .collect()
}

#[test]
fn is_task_file_when_extension_tctto_in_any_case_then_true() {
    assert!(is_task_file(&FileId::from_string("dir/PlcTask.TcTTO")));
    assert!(is_task_file(&FileId::from_string("PlcTask.tctto")));
    assert!(!is_task_file(&FileId::from_string("MAIN.TcPOU")));
    assert!(!is_task_file(&FileId::from_string("TcTTO")));
}

#[spec_test(REQ_TTF_sources_008)]
fn libraries_when_project_has_task_files_then_one_configuration_named_after_project() {
    let mut project = SourceProject::new();
    // Listed in this order, which is not the order of the file names.
    add_project(
        &mut project,
        "Tests",
        &[
            ("Slow.TcTTO", task_file("Slow", 100_000, 30, &["MAIN"])),
            ("MAIN.TcPOU", MAIN.to_string()),
            ("Fast.TcTTO", task_file("Fast", 1_000, 10, &[])),
        ],
    );

    let configurations = all_configurations(&mut project);

    let [configuration] = configurations.as_slice() else {
        panic!("expected one configuration, found {configurations:?}");
    };
    assert_eq!(configuration.name.original(), "Tests");
    assert_eq!(
        configuration.name.span.file_id,
        FileId::from_string("Tests.plcproj")
    );
    let resource = only_resource(configuration);
    assert_eq!(resource.name.original(), "Tests");
    assert_eq!(resource.resource.original(), "PLC");
    assert_eq!(task_names(resource), ["Slow", "Fast"]);
    let programs: Vec<(&str, &str)> = resource
        .programs
        .iter()
        .map(|program| {
            (
                program.name.original().as_str(),
                program.task_name.as_ref().unwrap().original().as_str(),
            )
        })
        .collect();
    assert_eq!(programs, [("MAIN", "Slow")]);
}

#[test]
fn libraries_when_two_projects_have_task_files_then_one_configuration_each() {
    let mut project = SourceProject::new();
    add_project(
        &mut project,
        "First",
        &[("a/PlcTask.TcTTO", task_file("PlcTask", 10_000, 20, &[]))],
    );
    add_project(
        &mut project,
        "Second",
        &[("b/PlcTask.TcTTO", task_file("PlcTask", 10_000, 20, &[]))],
    );

    let configurations = all_configurations(&mut project);

    let names: Vec<&str> = configurations
        .iter()
        .map(|configuration| configuration.name.original().as_str())
        .collect();
    assert_eq!(names, ["First", "Second"]);
}

#[test]
fn libraries_when_project_manifest_unknown_then_labelled_at_first_task_file() {
    let mut project = SourceProject::new();
    let file_id = FileId::from_string("PlcTask.TcTTO");
    project.add_source(file_id.clone(), task_file("PlcTask", 10_000, 20, &[]));
    project.set_file_project(file_id.clone(), "Tests");

    let configurations = all_configurations(&mut project);

    assert_eq!(configurations[0].name.span.file_id, file_id);
}

#[test]
fn libraries_when_task_file_in_no_project_then_configuration_named_after_task() {
    let mut project = SourceProject::new();
    project.add_source(
        FileId::from_string("PlcTask.TcTTO"),
        task_file("PlcTask", 10_000, 20, &["MAIN"]),
    );

    let configurations = all_configurations(&mut project);

    let [configuration] = configurations.as_slice() else {
        panic!("expected one configuration, found {configurations:?}");
    };
    assert_eq!(configuration.name.original(), "PlcTask");
}

#[spec_test(REQ_TTF_sources_009)]
fn libraries_when_project_has_no_task_file_then_no_configuration() {
    let mut project = SourceProject::new();
    add_project(&mut project, "Tests", &[("MAIN.TcPOU", MAIN.to_string())]);

    let configurations = all_configurations(&mut project);

    assert!(configurations.is_empty());
}

#[spec_test(REQ_TTF_sources_010)]
fn libraries_when_configuration_in_source_and_task_file_then_both_kept_unchanged() {
    let mut project = SourceProject::new();
    project.add_source(
        FileId::from_string("config.st"),
        "CONFIGURATION Written
  RESOURCE Cpu ON PLC
    TASK Own(INTERVAL := T#5ms, PRIORITY := 1);
    PROGRAM instance WITH Own : MAIN;
  END_RESOURCE
END_CONFIGURATION"
            .to_string(),
    );
    add_project(
        &mut project,
        "Tests",
        &[("PlcTask.TcTTO", task_file("PlcTask", 10_000, 20, &["MAIN"]))],
    );

    let configurations = all_configurations(&mut project);

    let summary: Vec<(&str, Vec<&str>)> = configurations
        .iter()
        .map(|configuration| {
            (
                configuration.name.original().as_str(),
                task_names(only_resource(configuration)),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [("Written", vec!["Own"]), ("Tests", vec!["PlcTask"])]
    );
}

#[test]
fn libraries_when_task_file_removed_then_not_in_configuration() {
    let mut project = SourceProject::new();
    add_project(
        &mut project,
        "Tests",
        &[
            ("Fast.TcTTO", task_file("Fast", 1_000, 10, &[])),
            ("Slow.TcTTO", task_file("Slow", 100_000, 30, &[])),
        ],
    );
    project.remove_source(&FileId::from_string("Fast.TcTTO"));

    let configurations = all_configurations(&mut project);

    assert_eq!(task_names(only_resource(&configurations[0])), ["Slow"]);
}
