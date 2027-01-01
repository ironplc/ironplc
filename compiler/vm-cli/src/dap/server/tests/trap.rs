//! Tests of a scan that traps.

use ironplc_container::opcode;

use super::*;
use crate::dap::client::REQUEST_NOT_APPLICABLE;
use crate::dap::session::THREAD_ID;

/// A scan whose division on line 11 traps. The division is the last
/// instruction of its line, so an offset past it reports line 12.
fn trapping_scan_container_file() -> (tempfile::NamedTempFile, String) {
    #[rustfmt::skip]
    let scan: Vec<u8> = vec![
        opcode::LOAD_TRUE,                 // offset 0, line 10
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::LOAD_VAR_I32, 0x00, 0x00,  // offset 4, line 11
        opcode::LOAD_FALSE,
        opcode::DIV_I32,
        opcode::STORE_VAR_I32, 0x00, 0x00, // offset 9, line 12
        opcode::RET_VOID,
    ];
    scan_container_file(&scan, 2, &[(0, 10), (4, 11), (9, 12)])
}

#[test]
fn serve_when_scan_traps_then_stops_with_exception_and_message() {
    let (_file, path) = trapping_scan_container_file();
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "disconnect"}),
    ]);

    let message = "V4001 - runtime error: divide by zero (task 0, instance 0)";
    let stopped = events(&out, "stopped");
    assert_eq!(stopped.len(), 1, "messages: {out:?}");
    assert_eq!(stopped[0]["body"]["reason"], "exception");
    assert_eq!(stopped[0]["body"]["threadId"], THREAD_ID);
    assert_eq!(stopped[0]["body"]["text"], message);
    // The debug console carries the message too.
    assert!(events(&out, "output").iter().any(|e| {
        e["body"]["category"] == "stderr" && e["body"]["output"] == format!("{message}\n")
    }));
    // The session stays open until the client ends it.
    assert!(events(&out, "terminated").is_empty());
    assert_eq!(responses(&out, "disconnect")[0]["success"], true);
}

#[test]
fn serve_when_scan_traps_then_inspection_shows_the_failing_line_and_values() {
    let (_file, path) = trapping_scan_container_file();
    let out = run_server(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "threads"}),
        json!({"seq": 5, "type": "request", "command": "stackTrace",
               "arguments": {"threadId": 1}}),
        json!({"seq": 6, "type": "request", "command": "scopes",
               "arguments": {"frameId": 0}}),
        json!({"seq": 7, "type": "request", "command": "variables",
               "arguments": {"variablesReference": MAIN_LOCALS}}),
        json!({"seq": 8, "type": "request", "command": "disconnect"}),
    ]);

    assert_eq!(responses(&out, "threads")[0]["success"], true);
    let frames = &responses(&out, "stackTrace")[0]["body"]["stackFrames"];
    assert_eq!(frames.as_array().unwrap().len(), 1);
    assert_eq!(frames[0]["name"], "MAIN");
    assert_eq!(frames[0]["line"], 11);
    assert_eq!(responses(&out, "scopes")[0]["success"], true);
    // Line 10 ran, so its store is visible.
    let variables = &responses(&out, "variables")[0]["body"]["variables"];
    assert_eq!(variables[0]["value"], "1");
}

#[test]
fn serve_when_scan_trapped_then_execution_control_refused() {
    let (_file, path) = trapping_scan_container_file();
    let mut requests = vec![
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
    ];
    let refused = ["continue", "next", "stepIn", "stepOut", "ironplc/stepScan"];
    requests.extend(refused.iter().map(|command| {
        json!({"seq": 4, "type": "request", "command": command,
               "arguments": {"threadId": 1}})
    }));
    requests.push(json!({"seq": 5, "type": "request", "command": "disconnect"}));

    let out = run_server(&requests);

    for command in refused {
        let response = responses(&out, command)[0];
        assert_eq!(response["success"], false, "{command}");
        assert_eq!(response["message"], REQUEST_NOT_APPLICABLE, "{command}");
    }
    // None of them ran the program again.
    assert_eq!(events(&out, "stopped").len(), 1);
    assert_eq!(responses(&out, "disconnect")[0]["success"], true);
}
