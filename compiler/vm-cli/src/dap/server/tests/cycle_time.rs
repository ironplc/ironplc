//! Tests of the time between two scans: the `INTERVAL` of the task, or what the
//! session assumes without one.

use ironplc_vm::DEFAULT_FREEWHEELING_INTERVAL;

use super::*;

/// The same container as [`scan_container_file`], but with a task that
/// declares an `INTERVAL` — so the session has a cycle time to work from
/// and assumes nothing.
fn cyclic_scan_container_file() -> (tempfile::NamedTempFile, String) {
    let container = ContainerBuilder::new()
        .num_variables(1)
        .add_function(FunctionId::INIT, &[0x8C], 0, 1, 0)
        .add_function(FunctionId::SCAN, &[0x8C], 0, 1, 0)
        .max_call_depth(1)
        .add_var_name(a_var_name())
        .add_func_name(FuncNameEntry {
            function_id: FunctionId::SCAN,
            name: "MAIN".into(),
        })
        .add_source_file(demo_source_file())
        .add_line_map_entry(line_entry(FunctionId::SCAN, 0, 10))
        .add_task(TaskEntry {
            task_type: TaskType::Cyclic,
            interval_us: 100_000,
            ..a_task(TaskId::new(0))
        })
        .add_program_instance(a_program(InstanceId::new(0), TaskId::new(0)))
        .build();
    write_container_to_temp(&container)
}

/// The `output` event bodies the session wrote to the debug console.
fn console_lines(out: &[Value]) -> Vec<String> {
    events(out, "output")
        .iter()
        .filter(|e| e["body"]["category"] == "console")
        .map(|e| e["body"]["output"].as_str().unwrap_or("").to_string())
        .collect()
}

#[test]
fn serve_when_freewheeling_program_then_reports_assumed_cycle_time() {
    // A program with no INTERVAL has no cycle time of its own, so the
    // session assumes one — and has to say so, because every timer in the
    // program elapses on that assumption.
    let (_file, path) = scan_container_file(&[0x8C], 0, &[(0, 10)]);
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "scanLimit": 1}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "disconnect"}),
    ]);

    let lines = console_lines(&out);
    assert_eq!(lines.len(), 1, "console: {lines:?}");
    assert!(lines[0].contains("100 ms"), "console: {lines:?}");
    assert!(
        lines[0].contains("launch configuration"),
        "the notice says where to change it: {lines:?}"
    );
}

#[test]
fn serve_when_freewheeling_interval_supplied_then_reports_that_cycle_time() {
    let (_file, path) = scan_container_file(&[0x8C], 0, &[(0, 10)]);
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "scanLimit": 1,
                             "freewheelingIntervalMs": 5}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "disconnect"}),
    ]);

    let lines = console_lines(&out);
    assert!(lines[0].contains("5 ms"), "console: {lines:?}");
}

#[test]
fn serve_when_freewheeling_interval_out_of_range_then_reports_the_default() {
    // A typo in a launch configuration should not stop the session from
    // starting, but the notice still reports what was actually used.
    let (_file, path) = scan_container_file(&[0x8C], 0, &[(0, 10)]);
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "scanLimit": 1,
                             "freewheelingIntervalMs": 0}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "disconnect"}),
    ]);

    assert_eq!(responses(&out, "launch")[0]["success"], true);
    let lines = console_lines(&out);
    assert!(lines[0].contains("100 ms"), "console: {lines:?}");
}

#[test]
fn serve_when_cyclic_program_then_assumes_nothing() {
    let (_file, path) = cyclic_scan_container_file();
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "scanLimit": 1}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "disconnect"}),
    ]);

    assert!(console_lines(&out).is_empty());
}

/// Drives the incrementing container on a cyclic task at `interval_us`,
/// with a breakpoint on `line` and `body` between `configurationDone` and
/// `disconnect`.
///
/// The container's scan maps offset 0 to line 10 and its `RET_VOID` to line
/// 11, so a breakpoint on line 11 puts each stop one whole scan after the
/// last, and one on line 10 stops before the cycle's work.
fn timed_session(interval_us: u64, line: i64, body: &[Value]) -> Vec<Value> {
    let (_file, path) = incrementing_scan_container_with_task(TaskEntry {
        task_type: TaskType::Cyclic,
        interval_us,
        ..a_task(TaskId::new(0))
    });
    let mut msgs = vec![
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
        json!({"seq": 3, "type": "request", "command": "setBreakpoints",
               "arguments": {"source": {"path": "demo.st"},
                             "breakpoints": [{"line": line}]}}),
        json!({"seq": 4, "type": "request", "command": "configurationDone"}),
    ];
    msgs.extend(body.iter().cloned());
    msgs.push(json!({"seq": 90, "type": "request", "command": "disconnect"}));
    run_server(&msgs)
}

/// A `continue` request, then a read of the Runtime scope at the next stop.
fn resume_and_read_uptime(seq: i64) -> [Value; 2] {
    [
        json!({"seq": seq, "type": "request", "command": "continue",
               "arguments": {"threadId": 1}}),
        json!({"seq": seq + 1, "type": "request", "command": "variables",
               "arguments": {"variablesReference": RUNTIME}}),
    ]
}

/// The `systemUptime` value, in milliseconds, from each `variables`
/// response in order.
fn uptimes(out: &[Value]) -> Vec<i64> {
    responses(out, "variables")
        .iter()
        .map(|scope| {
            let entry = &scope["body"]["variables"][1];
            assert_eq!(entry["name"], "systemUptime");
            entry["value"].as_str().unwrap().parse().unwrap()
        })
        .collect()
}

#[test]
fn serve_when_task_declares_interval_then_uptime_advances_by_that_interval() {
    // Issue #1397: program time advanced a flat 1 ms per scan whatever the
    // task declared, so a timer elapsed after a scan count unrelated to the
    // configuration. The rate is the task's, which is also the rate `run`
    // works from, so the two agree on when a timer elapses.
    let mut body = vec![json!({"seq": 5, "type": "request", "command": "variables",
                               "arguments": {"variablesReference": RUNTIME}})];
    body.extend(resume_and_read_uptime(6));
    let out = timed_session(100_000, 11, &body);

    assert_eq!(
        uptimes(&out),
        vec![0, 100],
        "the first scan runs at time zero and each scan is one 100 ms cycle"
    );
}

#[test]
fn serve_when_scan_pauses_midway_then_next_scan_advances_one_interval() {
    // A round that paused mid-scan ran no cycle, so it must not move the
    // clock: otherwise a timer would depend on how many times the user
    // stopped, and the scan after a breakpoint would start late. The stop
    // is on the scan's first line and the step lands on its second, so no
    // cycle finishes between the two readings.
    let mut body = vec![
        json!({"seq": 5, "type": "request", "command": "variables",
               "arguments": {"variablesReference": RUNTIME}}),
        json!({"seq": 6, "type": "request", "command": "next",
               "arguments": {"threadId": 1}}),
    ];
    body.extend(resume_and_read_uptime(7));
    let out = timed_session(100_000, 10, &body);

    assert_eq!(
        uptimes(&out),
        vec![0, 100],
        "one cycle ran, so program time moved one interval; the breakpoint \
         and the step in between moved it none"
    );
}

#[test]
fn serve_when_task_interval_is_zero_then_falls_back_to_the_assumed_rate() {
    // A task table that names no positive rate says nothing about how fast
    // to scan, which is the freewheeling situation under another name. A
    // frozen clock would stop every timer without saying why.
    let out = timed_session(0, 11, &resume_and_read_uptime(5));

    assert_eq!(
        uptimes(&out),
        vec![DEFAULT_FREEWHEELING_INTERVAL.as_millis() as i64]
    );
}
