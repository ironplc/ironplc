//! Tests of `ironplc/variableList` and `ironplc/variableHistory`
//! (`specs/design/variable-history.md` §3).

use ironplc_test::read_shared_resource;
use spec_test_macro::spec_test;

use super::*;

const LIST: &str = "ironplc/variableList";
const HISTORY: &str = "ironplc/variableHistory";

/// Counts its scans up from 5, and divides by zero in the third.
const COUNTING_PROGRAM: &str = "\
PROGRAM main
VAR
  n : INT := 5;
  q : INT;
END_VAR
  n := n + 1;
  q := 10 / (8 - n);
END_PROGRAM
";

/// The line that [`COUNTING_PROGRAM`] runs after it has counted the scan.
const AFTER_COUNTING: i64 = 7;

/// Runs [`COUNTING_PROGRAM`] to its first stop at one of `lines`, or to the
/// division by zero.
fn counting_stopped_at(lines: &[i64]) -> Session {
    Session::stopped_at(&compile_to_container(COUNTING_PROGRAM), lines)
}

/// The number of the line of `source` that holds `text`.
fn line_of(source: &str, text: &str) -> i64 {
    let index = source.lines().position(|line| line.contains(text));
    index.unwrap() as i64 + 1
}

/// The scans that `session` has recorded, each with its program time.
fn recorded_scans(session: &mut Session) -> Value {
    session.request(HISTORY, json!({ "evaluateNames": [] }))["scans"].take()
}

/// The names in the list of variables, and then those in the history of `n`.
fn names(session: &mut Session) -> Vec<String> {
    let list = session.request(LIST, json!({}));
    let history = session.request(HISTORY, json!({ "evaluateNames": ["n"] }));
    let all = [&list, &history].into_iter().flat_map(|answer| {
        let variables = answer["variables"].as_array().unwrap().iter();
        variables.map(|variable| variable["evaluateName"].as_str().unwrap().to_string())
    });
    all.collect()
}

/// The examples ask for a variable that the program does not have.
#[spec_test(REQ_VH_vm_cli_006)]
fn ironplcvmd_when_five_scans_then_same_as_examples() {
    let examples: Value =
        serde_json::from_str(&read_shared_resource("variable_history.json")).unwrap();
    let source = read_shared_resource("variable_history.st");
    let options = CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3);
    let first_line = line_of(&source, "Scans := Scans + 1");
    let mut session = Session::stopped_at(&compile_with(&source, &options), &[first_line]);
    for _ in 0..5 {
        session.resume();
    }

    assert_eq!(session.request(LIST, json!({})), examples["variableList"]);
    let arguments = examples["variableHistoryArguments"].clone();
    let history = session.request(HISTORY, arguments);
    assert_eq!(history, examples["variableHistory"]);
}

#[spec_test(REQ_VH_vm_cli_001)]
fn ironplcvmd_when_scans_complete_without_stop_then_records_initial_values_and_each_scan() {
    let mut session = counting_stopped_at(&[]);

    let history = session.request(HISTORY, json!({ "evaluateNames": ["n"] }));
    assert_eq!(history["scans"], json!([[0, 0.0], [1, 0.0], [2, 100.0]]));
    assert_eq!(
        history["variables"][0]["points"],
        json!([
            { "scan": 0, "number": 5.0, "text": "5" },
            { "scan": 1, "number": 6.0, "text": "6" },
            { "scan": 2, "number": 7.0, "text": "7" },
        ])
    );
}

#[spec_test(REQ_VH_vm_cli_002)]
fn ironplcvmd_when_scan_is_interrupted_then_records_it_only_when_it_completes() {
    let mut session = counting_stopped_at(&[AFTER_COUNTING]);
    let first_stop = recorded_scans(&mut session);
    session.resume();
    let second_stop = recorded_scans(&mut session);
    session.resume();
    // The breakpoint in the third scan, and the division by zero after it.
    let third_stop = recorded_scans(&mut session);
    session.resume();
    let fault = recorded_scans(&mut session);

    assert_eq!(first_stop, json!([[0, 0.0]]));
    assert_eq!(second_stop, json!([[0, 0.0], [1, 0.0]]));
    assert_eq!(third_stop, json!([[0, 0.0], [1, 0.0], [2, 100.0]]));
    assert_eq!(fault, third_stop);
}

#[spec_test(REQ_VH_vm_cli_003)]
fn ironplcvmd_when_stopped_then_answers_list_and_history() {
    let mut session = counting_stopped_at(&[AFTER_COUNTING]);
    let breakpoint = names(&mut session);
    for _ in 0..3 {
        session.resume();
    }
    let fault = names(&mut session);

    assert_eq!(breakpoint, ["n", "q", "n"]);
    assert_eq!(fault, breakpoint);
}

#[spec_test(REQ_VH_vm_cli_003)]
fn ironplcvmd_when_not_stopped_then_refuses_list_and_history() {
    let container = write_container(&compile_to_container(COUNTING_PROGRAM));
    let launch = json!({ "program": container.path(), "scanLimit": 1 });
    let list = json!({"seq": 1, "type": "request", "command": LIST});
    let history = json!({"seq": 2, "type": "request", "command": HISTORY,
                         "arguments": { "evaluateNames": ["n"] }});
    let messages = run_dap(&[
        list.clone(),
        history.clone(),
        json!({"seq": 3, "type": "request", "command": "initialize"}),
        json!({"seq": 4, "type": "request", "command": "launch", "arguments": launch}),
        list.clone(),
        history.clone(),
        json!({"seq": 5, "type": "request", "command": "configurationDone"}),
        // The program has ended after its first scan.
        list,
        history,
        json!({"seq": 6, "type": "request", "command": "disconnect"}),
    ]);

    for command in [LIST, HISTORY] {
        let refused: Vec<&Value> = messages
            .iter()
            .filter(|message| message["command"] == command)
            .map(|message| &message["message"])
            .collect();
        assert_eq!(refused, ["requestNotApplicable"; 3], "{command}");
    }
}

#[spec_test(REQ_VH_vm_cli_004)]
fn ironplcvmd_when_stopped_within_scan_then_current_value_differs_from_last_point() {
    let mut session = counting_stopped_at(&[AFTER_COUNTING]);

    let history = session.request(HISTORY, json!({ "evaluateNames": ["n"] }));
    assert_eq!(
        history["variables"],
        json!([{ "evaluateName": "n", "value": "6",
                 "points": [{ "scan": 0, "number": 5.0, "text": "5" }],
                 "current": 6.0 }])
    );
}

#[spec_test(REQ_VH_vm_cli_005)]
fn ironplcvmd_when_asked_at_several_stops_then_same_history_id() {
    let mut session = counting_stopped_at(&[AFTER_COUNTING]);
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(session.request(LIST, json!({}))["historyId"].take());
        ids.push(session.request(HISTORY, json!({ "evaluateNames": [] }))["historyId"].take());
        session.resume();
    }

    assert_eq!(ids, vec![json!(1); 6]);
}

#[test]
fn ironplcvmd_when_history_arguments_invalid_then_error_says_what_is_missing() {
    let container = write_container(&compile_to_container(COUNTING_PROGRAM));
    let launch = json!({ "program": container.path(), "stopOnEntry": true });
    let messages = run_dap(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch", "arguments": launch}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": HISTORY, "arguments": {}}),
        json!({"seq": 5, "type": "request", "command": "threads"}),
    ]);

    let answer = response(&messages, HISTORY);
    assert_eq!(answer["success"], false);
    assert_eq!(answer["message"], "missing field `evaluateNames`");
    // The session goes on.
    assert_eq!(response(&messages, "threads")["success"], true);
}
