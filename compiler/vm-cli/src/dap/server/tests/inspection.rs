//! Tests of what a client sees of a paused program: its thread, its scopes and
//! their variables.

use ironplc_container::TaskNameEntry;

use super::*;
use crate::dap::session::{thread_name, UNNAMED_THREAD};

/// A container whose one program instance runs under task 4, which is
/// second in the task table, and which records `names` as task names.
fn container_with_task_names(names: &[(u16, &str)]) -> Container {
    let mut builder = ContainerBuilder::new()
        .add_task(a_task(TaskId::new(9)))
        .add_task(a_task(TaskId::new(4)))
        .add_program_instance(a_program(InstanceId::new(0), TaskId::new(4)));
    for (task_index, name) in names {
        builder = builder.add_task_name(TaskNameEntry {
            task_index: *task_index,
            name: name.to_string(),
        });
    }
    builder.build()
}

#[test]
fn thread_name_when_instance_task_named_then_uses_task_name() {
    let container = container_with_task_names(&[(0, "Other"), (1, "Fast_Task")]);

    assert_eq!(thread_name(&container), "Fast_Task");
}

#[test]
fn thread_name_when_instance_task_unnamed_then_plc() {
    let container = container_with_task_names(&[(0, "Other")]);

    assert_eq!(thread_name(&container), UNNAMED_THREAD);
}

#[test]
fn serve_when_runtime_scope_at_entry_then_reports_no_completed_scans() {
    // `scan_count` counts *completed* cycles, so the entry stop -- which
    // happens before the first cycle runs -- reports 0. A falsy check
    // somewhere in the chain would render this as absent instead of zero.
    let (_file, path) = incrementing_scan_container_file();
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "stopOnEntry": true}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "variables",
               "arguments": {"variablesReference": RUNTIME}}),
        json!({"seq": 5, "type": "request", "command": "disconnect"}),
    ]);

    let vars = responses(&out, "variables");
    assert_eq!(vars.len(), 1);
    assert_eq!(vars[0]["body"]["variables"][0]["name"], "scanCount");
    assert_eq!(vars[0]["body"]["variables"][0]["value"], "0");
}

#[test]
fn serve_when_scopes_requested_then_offers_groups_with_variables_and_runtime() {
    let (_file, path) = incrementing_scan_container_file();
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "stopOnEntry": true}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "scopes",
               "arguments": {"frameId": 0}}),
        json!({"seq": 5, "type": "request", "command": "disconnect"}),
    ]);

    let scopes = &responses(&out, "scopes")[0]["body"]["scopes"];
    // Not "Variables" -- that would render as Variables > Variables inside
    // the client's variables pane.
    assert_eq!(scopes[0]["name"], "Locals");
    assert_eq!(scopes[1]["name"], "Runtime");
    // The two scopes must be addressable independently.
    assert_ne!(
        scopes[0]["variablesReference"],
        scopes[1]["variablesReference"]
    );
}

#[test]
fn serve_when_runtime_scope_expanded_then_shows_scan_count_advancing() {
    // The Runtime scope is what replaces the old "show scan count" button:
    // the client re-reads it at each stop, so the value must track cycles.
    let (_file, path) = incrementing_scan_container_file();
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
        json!({"seq": 3, "type": "request", "command": "setBreakpoints",
               "arguments": {"source": {"path": "demo.st"},
                             "breakpoints": [{"line": 11}]}}),
        json!({"seq": 4, "type": "request", "command": "configurationDone"}),
        json!({"seq": 5, "type": "request", "command": "variables",
               "arguments": {"variablesReference": RUNTIME}}),
        json!({"seq": 6, "type": "request", "command": "continue",
               "arguments": {"threadId": 1}}),
        json!({"seq": 7, "type": "request", "command": "variables",
               "arguments": {"variablesReference": RUNTIME}}),
        json!({"seq": 8, "type": "request", "command": "disconnect"}),
    ]);

    let vars = responses(&out, "variables");
    for scope in &vars {
        assert_eq!(scope["body"]["variables"][0]["name"], "scanCount");
        assert_eq!(scope["body"]["variables"][0]["type"], "ULINT");
    }
    let first: u64 = vars[0]["body"]["variables"][0]["value"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let second: u64 = vars[1]["body"]["variables"][0]["value"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(second, first + 1, "runtime scan count must advance a cycle");
}

#[test]
fn serve_when_runtime_scope_at_entry_then_reports_zero_uptime() {
    // The container under test declares no uptime globals, so the program
    // itself cannot read the clock -- the VM tracks it regardless, which is
    // the whole point of the entry. At the entry stop no scan has started,
    // so it is 0.
    let (_file, path) = incrementing_scan_container_file();
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "stopOnEntry": true}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "variables",
               "arguments": {"variablesReference": RUNTIME}}),
        json!({"seq": 5, "type": "request", "command": "disconnect"}),
    ]);

    let uptime = &responses(&out, "variables")[0]["body"]["variables"][1];
    assert_eq!(uptime["name"], "systemUptime");
    assert_eq!(uptime["type"], "LINT");
    assert_eq!(uptime["value"], "0");
}

#[test]
fn serve_when_runtime_scope_expanded_then_shows_system_uptime_advancing() {
    // Time must be observable from one stop to the next; how *fast* it
    // advances is the debug driver's business (issue #1397), so this only
    // asserts that it moves forward.
    let (_file, path) = incrementing_scan_container_file();
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
        json!({"seq": 3, "type": "request", "command": "setBreakpoints",
               "arguments": {"source": {"path": "demo.st"},
                             "breakpoints": [{"line": 11}]}}),
        json!({"seq": 4, "type": "request", "command": "configurationDone"}),
        json!({"seq": 5, "type": "request", "command": "variables",
               "arguments": {"variablesReference": RUNTIME}}),
        json!({"seq": 6, "type": "request", "command": "continue",
               "arguments": {"threadId": 1}}),
        json!({"seq": 7, "type": "request", "command": "variables",
               "arguments": {"variablesReference": RUNTIME}}),
        json!({"seq": 8, "type": "request", "command": "disconnect"}),
    ]);

    let vars = responses(&out, "variables");
    let uptime_of = |scope: &Value| -> i64 {
        let entry = &scope["body"]["variables"][1];
        assert_eq!(entry["name"], "systemUptime");
        assert_eq!(entry["type"], "LINT");
        entry["value"].as_str().unwrap().parse().unwrap()
    };
    assert!(
        uptime_of(vars[1]) > uptime_of(vars[0]),
        "runtime uptime must advance between stops"
    );
}

#[test]
fn serve_when_variables_reference_unknown_then_returns_no_variables() {
    // A handle the server never issued must not fall back to the program
    // variables, which is what the pre-Runtime-scope code did.
    let (_file, path) = incrementing_scan_container_file();
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "stopOnEntry": true}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "variables",
               "arguments": {"variablesReference": 99}}),
        json!({"seq": 5, "type": "request", "command": "disconnect"}),
    ]);

    let vars = responses(&out, "variables");
    assert_eq!(vars[0]["success"], true);
    assert_eq!(vars[0]["body"]["variables"].as_array().unwrap().len(), 0);
}
