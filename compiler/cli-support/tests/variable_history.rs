//! The answers to `ironplc/variableList` and `ironplc/variableHistory`
//! (`specs/design/variable-history.md` §3.1 and §3.2).

use std::time::Duration;

use ironplc_cli_support::variable_history::{HistoryId, ProgramHistory, VariableHistoryArguments};
use ironplc_codegen::EmptyLookup;
use ironplc_container::Container;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_project::MemoryBackedProject;
use ironplc_test::read_shared_resource;
use ironplc_vm::test_support::{load_and_start, TestVm};
use ironplc_vm::{VmBuffers, VmRunning};
use ironplc_vm_variables::{AccessError, ScanNumber, Value, Variable, Variables};
use serde_json::{json, Value as Json};

const SCAN_TIME: Duration = Duration::from_millis(100);

/// The program that the example answers are about.
fn compile() -> Container {
    let options = CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3);
    let mut project = MemoryBackedProject::new(options);
    let source = read_shared_resource("variable_history.st");
    project.add_source(FileId::from_string("main.st"), source);
    let output = ironplc_project::compile(&mut project, &EmptyLookup, Vec::new());
    output.container.unwrap()
}

/// Hands `test` the program, started, and the first history a server starts.
fn with_history(test: impl FnOnce(&Container, &mut TestVm<'_>, ProgramHistory)) {
    let container = compile();
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = load_and_start(&container, &mut bufs).unwrap();
    let history = ProgramHistory::new(HistoryId::default().next(), &container, &*vm).unwrap();
    test(&container, &mut vm, history);
}

fn find(container: &Container, name: &str) -> Variable {
    Variables::new(container).unwrap().find(name).unwrap()
}

/// The answer of `history` to `ironplc/variableHistory` with `arguments`.
fn recent(history: &ProgramHistory, vm: &VmRunning<'_>, arguments: Json) -> Json {
    let arguments: VariableHistoryArguments = serde_json::from_value(arguments).unwrap();
    serde_json::to_value(history.recent(vm, &arguments)).unwrap()
}

#[test]
fn answers_when_five_scans_then_same_as_examples() {
    let examples: Json =
        serde_json::from_str(&read_shared_resource("variable_history.json")).unwrap();
    with_history(|_, vm, mut history| {
        for scan in 1..=5 {
            let program_time = SCAN_TIME * (scan - 1);
            vm.run_round(program_time).unwrap();
            history.record(&**vm, ScanNumber::new(scan.into()), program_time);
        }

        let list = serde_json::to_value(history.list()).unwrap();
        assert_eq!(list, examples["variableList"]);
        let arguments = examples["variableHistoryArguments"].clone();
        assert_eq!(recent(&history, vm, arguments), examples["variableHistory"]);
    });
}

#[test]
fn recent_when_more_scans_than_capacity_then_first_scan_is_oldest_recorded() {
    with_history(|_, vm, mut history| {
        for scan in 1..=417 {
            history.record(&**vm, ScanNumber::new(scan), Duration::ZERO);
        }

        let answer = recent(&history, vm, json!({ "evaluateNames": [], "after": 416 }));
        assert_eq!(
            answer,
            json!({ "historyId": 1, "firstScan": 218, "scans": [[417, 0.0]], "variables": [] })
        );
    });
}

#[test]
fn recent_when_no_after_then_starts_with_initial_values() {
    with_history(|container, vm, mut history| {
        let level = find(container, "Level");
        level.write(vm, &Value::Real(f64::NAN)).unwrap();
        history.record(&**vm, ScanNumber::new(1), Duration::from_micros(1_500));
        // This value is current, and in no recorded scan.
        level.write(vm, &Value::Real(2.0)).unwrap();

        assert_eq!(
            recent(&history, vm, json!({ "evaluateNames": ["level"] })),
            json!({ "historyId": 1, "firstScan": 0, "scans": [[0, 0.0], [1, 1.5]],
              "variables": [
                { "evaluateName": "Level", "value": "2",
                  "points": [ { "scan": 0, "number": 0.5, "text": "0.5" },
                              { "scan": 1, "text": "NaN" } ],
                  "current": 2.0 } ] })
        );
    });
}

#[test]
fn new_when_no_debug_section_then_error() {
    let mut container = compile();
    container.debug_section = None;
    let bufs = VmBuffers::from_container(&container);
    assert_eq!(
        ProgramHistory::new(HistoryId::default(), &container, &bufs).err(),
        Some(AccessError::NoDebugSection)
    );
}
