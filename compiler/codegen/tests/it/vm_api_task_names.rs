//! Tests that a task's name reaches the VM's task listing through the whole
//! pipeline: parse -> compile (which writes the TASK_NAME debug sub-table) ->
//! `VmRunning::tasks()` (which reads it). The container and VM crates each
//! test their half; this pins that the halves agree.

use ironplc_parser::options::CompilerOptions;
use ironplc_vm::test_support::load_and_start;

use crate::common::{parse_and_compile, VmBuffers};

/// The names the VM lists for the tasks `source` compiles to.
fn listed_names(source: &str) -> Vec<Option<String>> {
    let container = parse_and_compile(source, &CompilerOptions::default());
    let mut bufs = VmBuffers::from_container(&container);
    let vm = load_and_start(&container, &mut bufs).unwrap();
    vm.tasks().map(|t| t.name.map(str::to_string)).collect()
}

#[test]
fn vm_api_when_task_declared_then_listing_names_it_as_written() {
    let names = listed_names(
        "CONFIGURATION config
           RESOURCE res ON PLC
             TASK Fast_Task (INTERVAL := T#10ms, PRIORITY := 1);
             PROGRAM p1 WITH Fast_Task : main;
           END_RESOURCE
         END_CONFIGURATION
         PROGRAM main
           VAR x : DINT; END_VAR
           x := 1;
         END_PROGRAM",
    );

    assert_eq!(names, vec![Some("Fast_Task".to_string())]);
}

#[test]
fn vm_api_when_program_has_no_configuration_then_listing_has_no_name() {
    let names = listed_names(
        "PROGRAM main
           VAR x : DINT; END_VAR
           x := 1;
         END_PROGRAM",
    );

    assert_eq!(names, vec![None]);
}
