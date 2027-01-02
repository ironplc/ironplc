//! End-to-end handshake tests for the `ironplcvmd` Debug Adapter Protocol
//! server (Phase 4.3). These spawn the real binary and drive the
//! `initialize` → `launch` → `disconnect` path over stdin/stdout, asserting
//! the framed responses and events, plus the two launch-precondition failures
//! (`NoDebugInfo`, `MultiInstanceUnsupported`), and the stop at a trap in a
//! compiled program.
//!
//! These spawn `ironplcvmd`, so they also serve as the regression test for the
//! binary being built at all: it is no longer behind a feature gate, and a
//! change that stops building it stops this file from running.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

use assert_cmd::cargo;
use ironplc_container::debug_section::{iec_type_tag, var_section, VarNameEntry};
use ironplc_container::{
    Container, ContainerBuilder, FunctionId, InstanceId, ProgramInstanceEntry, TaskEntry, TaskId,
    TaskType, VarIndex,
};
use ironplc_parser::options::{CompilerOptions, Dialect};
use serde_json::{json, Value};
use tempfile::NamedTempFile;

mod history;

/// Spec-conformance requirements generated from `specs/design/`. Referenced by
/// `#[spec_test(REQ_VH_vm_cli_NNN)]`. See vm-cli/build.rs.
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}

fn a_var_name() -> VarNameEntry {
    VarNameEntry {
        var_index: VarIndex::new(0),
        function_id: FunctionId::GLOBAL_SCOPE,
        var_section: var_section::VAR,
        iec_type_tag: iec_type_tag::DINT,
        name: "x".into(),
        type_name: "DINT".into(),
    }
}

fn a_task(task_id: TaskId) -> TaskEntry {
    TaskEntry {
        task_id,
        priority: 0,
        task_type: TaskType::Freewheeling,
        flags: 0x01,
        interval_us: 0,
        single_var_index: VarIndex::NO_SINGLE_VAR,
        watchdog_us: 0,
        input_image_offset: 0,
        output_image_offset: 0,
        reserved: [0; 4],
    }
}

fn a_program(instance_id: InstanceId, task_id: TaskId) -> ProgramInstanceEntry {
    ProgramInstanceEntry {
        instance_id,
        task_id,
        entry_function_id: FunctionId::new(0),
        var_table_offset: 0,
        var_table_count: 1,
        fb_instance_offset: 0,
        fb_instance_count: 0,
        init_function_id: FunctionId::new(0),
    }
}

fn write_container(container: &Container) -> NamedTempFile {
    let mut buf = Vec::new();
    container.write_to(&mut buf).unwrap();
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(&buf).unwrap();
    file.flush().unwrap();
    file
}

/// Single program instance with a debug section — launches successfully.
fn single_instance_debug_container() -> NamedTempFile {
    let container = ContainerBuilder::new()
        .num_variables(1)
        .add_function(FunctionId::new(0), &[0x8C], 0, 1, 0)
        .max_call_depth(1)
        .add_var_name(a_var_name())
        .build();
    write_container(&container)
}

/// Single instance but no debug section — fails `NoDebugInfo`.
fn no_debug_container() -> NamedTempFile {
    let container = ContainerBuilder::new()
        .num_variables(1)
        .add_function(FunctionId::new(0), &[0x8C], 0, 1, 0)
        .max_call_depth(1)
        .build();
    write_container(&container)
}

/// Two program instances with a debug section — fails `MultiInstanceUnsupported`.
fn multi_instance_container() -> NamedTempFile {
    let container = ContainerBuilder::new()
        .num_variables(1)
        .add_function(FunctionId::new(0), &[0x8C], 0, 1, 0)
        .max_call_depth(1)
        .add_var_name(a_var_name())
        .add_task(a_task(TaskId::new(0)))
        .add_task(a_task(TaskId::new(1)))
        .add_program_instance(a_program(InstanceId::new(0), TaskId::new(0)))
        .add_program_instance(a_program(InstanceId::new(1), TaskId::new(1)))
        .build();
    write_container(&container)
}

/// Content-Length framing for a request value.
fn frame(request: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(request).unwrap();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(&body);
    out
}

/// Decodes all Content-Length-framed messages in `bytes`.
fn parse_messages(bytes: &[u8]) -> Vec<Value> {
    let mut messages = Vec::new();
    let mut rest = bytes;
    while let Some(header_end) = find_subslice(rest, b"\r\n\r\n") {
        let header = std::str::from_utf8(&rest[..header_end]).unwrap();
        let len: usize = header
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length:"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let body_start = header_end + 4;
        let body_end = body_start + len;
        let body = &rest[body_start..body_end];
        messages.push(serde_json::from_slice(body).unwrap());
        rest = &rest[body_end..];
    }
    messages
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Spawns `ironplcvmd`, sends each request framed, closes stdin, and returns
/// the decoded response/event stream.
fn run_dap(requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(cargo::cargo_bin!("ironplcvmd"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    {
        let mut stdin = child.stdin.take().unwrap();
        for request in requests {
            stdin.write_all(&frame(request)).unwrap();
        }
        // stdin dropped here → the server sees EOF once it has drained input.
    }

    let mut stdout = child.stdout.take().unwrap();
    let mut out = Vec::new();
    stdout.read_to_end(&mut out).unwrap();
    child.wait().unwrap();

    parse_messages(&out)
}

#[test]
fn ironplcvmd_when_initialize_launch_disconnect_then_handshake_succeeds() {
    let container = single_instance_debug_container();
    let path = container.path().to_string_lossy().into_owned();

    let messages = run_dap(&[
        json!({"seq": 1, "type": "request", "command": "initialize",
               "arguments": {"adapterID": "ironplc"}}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
        json!({"seq": 3, "type": "request", "command": "disconnect"}),
    ]);

    // The container's task is freewheeling, so the session also writes the
    // assumed-cycle-time notice to the debug console after the launch response.
    assert_eq!(messages.len(), 5, "messages: {messages:?}");

    // initialize response with the single advertised capability.
    assert_eq!(messages[0]["type"], "response");
    assert_eq!(messages[0]["command"], "initialize");
    assert_eq!(messages[0]["success"], true);
    assert_eq!(
        messages[0]["body"]["supportsConfigurationDoneRequest"],
        true
    );

    // initialized event follows.
    assert_eq!(messages[1]["type"], "event");
    assert_eq!(messages[1]["event"], "initialized");

    // launch response.
    assert_eq!(messages[2]["command"], "launch");
    assert_eq!(messages[2]["success"], true);
    assert_eq!(messages[2]["request_seq"], 2);

    // The assumed-cycle-time notice, naming the value the run used.
    assert_eq!(messages[3]["event"], "output");
    assert_eq!(messages[3]["body"]["category"], "console");
    assert!(messages[3]["body"]["output"]
        .as_str()
        .unwrap_or_default()
        .contains("100 ms"));

    // disconnect response.
    assert_eq!(messages[4]["command"], "disconnect");
    assert_eq!(messages[4]["success"], true);
}

#[test]
fn ironplcvmd_when_launch_container_without_debug_then_no_debug_info() {
    let container = no_debug_container();
    let path = container.path().to_string_lossy().into_owned();

    let messages = run_dap(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
    ]);

    let launch = messages.iter().find(|m| m["command"] == "launch").unwrap();
    assert_eq!(launch["success"], false);
    // The failure carries the V6009 launch-no-debug-info code.
    assert!(launch["message"].as_str().unwrap().starts_with("V6009 - "));
}

#[test]
fn ironplcvmd_when_launch_multi_instance_then_multi_instance_unsupported() {
    let container = multi_instance_container();
    let path = container.path().to_string_lossy().into_owned();

    let messages = run_dap(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
    ]);

    let launch = messages.iter().find(|m| m["command"] == "launch").unwrap();
    assert_eq!(launch["success"], false);
    // The failure carries the V6010 multi-instance code plus the descriptive text.
    let message = launch["message"].as_str().unwrap();
    assert!(message.starts_with("V6010 - "));
    assert!(message.contains("MultiInstanceUnsupported"));
}

// --- Timing: the debugger follows the task's INTERVAL (issue #1397). --------

/// The issue's reproduction: a 100 ms task driving a `TON` whose `PT` spans
/// five cycles. Under a flat 1 ms per scan the timer needed 500 scans.
const TON_ON_A_100MS_TASK: &str = "
PROGRAM plc_prg
  VAR
    timer : TON;
    q : BOOL;
  END_VAR
  timer(IN := TRUE, PT := T#500ms, Q => q);
END_PROGRAM

CONFIGURATION config
  RESOURCE res ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM inst WITH plc_task : plc_prg;
  END_RESOURCE
END_CONFIGURATION
";

/// Gives the compiler the source text, so the container records line numbers.
struct OneSource<'a>(&'a str);

impl ironplc_codegen::SourceLookup for OneSource<'_> {
    fn source_bytes(&self, _file_id: &ironplc_dsl::core::FileId) -> Option<&[u8]> {
        Some(self.0.as_bytes())
    }
}

fn compile_to_container(source: &str) -> Container {
    compile_with(source, &CompilerOptions::default())
}

fn compile_with(source: &str, options: &CompilerOptions) -> Container {
    let library =
        ironplc_parser::parse_program(source, &ironplc_dsl::core::FileId::default(), options)
            .unwrap();
    let (analyzed, context) = ironplc_analyzer::stages::analyze(&[&library], options).unwrap();
    ironplc_codegen::compile(
        &ironplc_lowering::lower(
            &ironplc_analyzer::CleanAnalysis::new(&analyzed, &context).unwrap(),
        )
        .unwrap(),
        &OneSource(source),
    )
    .unwrap()
}

/// Walks the session one scan at a time, returning `(scanCount, systemUptime,
/// q)` at the start of each scan.
fn scan_by_scan(path: &str, scans: usize) -> Vec<(i64, i64, String)> {
    let mut requests = vec![
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "stopOnEntry": true}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
    ];
    let mut seq = 4;
    for _ in 0..scans {
        requests.push(
            json!({"seq": seq, "type": "request", "command": "variables",
                             "arguments": {"variablesReference": 2}}),
        );
        requests.push(
            json!({"seq": seq + 1, "type": "request", "command": "variables",
                             "arguments": {"variablesReference": 3}}),
        );
        requests.push(
            json!({"seq": seq + 2, "type": "request", "command": "ironplc/stepScan",
                             "arguments": {"threadId": 1}}),
        );
        seq += 3;
    }
    requests.push(json!({"seq": seq, "type": "request", "command": "disconnect"}));

    let messages = run_dap(&requests);
    let scopes: Vec<&Value> = messages
        .iter()
        .filter(|m| m["type"] == "response" && m["command"] == "variables")
        .collect();

    scopes
        .chunks(2)
        .filter(|pair| pair.len() == 2)
        .map(|pair| {
            let runtime = &pair[0]["body"]["variables"];
            let program = &pair[1]["body"]["variables"];
            let num = |v: &Value| -> i64 { v["value"].as_str().unwrap().parse().unwrap() };
            let q = program
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["name"] == "q")
                .map(|v| v["value"].as_str().unwrap().to_string())
                .unwrap_or_default();
            (num(&runtime[0]), num(&runtime[1]), q)
        })
        .collect()
}

#[test]
fn ironplcvmd_when_task_declares_interval_then_timers_follow_it() {
    // Issue #1397: program time advanced a flat 1 ms per scan, so this TON
    // elapsed at scan 500 rather than after the five 100 ms cycles its PT
    // actually spans.
    let container = write_container(&compile_to_container(TON_ON_A_100MS_TASK));
    let path = container.path().to_string_lossy().into_owned();

    let observed = scan_by_scan(&path, 8);

    let uptimes: Vec<i64> = observed.iter().map(|(_, uptime, _)| *uptime).collect();
    assert_eq!(
        uptimes,
        vec![0, 100, 200, 300, 400, 500, 600, 700],
        "each scan of a 100 ms task is 100 ms of program time"
    );

    let elapsed_at = observed
        .iter()
        .position(|(_, _, q)| q == "TRUE")
        .unwrap_or_else(|| panic!("Q never became TRUE within 8 scans: {observed:?}"));
    assert_eq!(
        observed[elapsed_at].0, 6,
        "PT := T#500ms spans five 100 ms cycles: {observed:?}"
    );
}

/// Each statement compiles to several instructions, and `total` calls a
/// function.
const STEPPING_PROGRAM: &str = "\
FUNCTION twice : INT
VAR_INPUT x : INT; END_VAR
  twice := x + x;
END_FUNCTION
PROGRAM main
VAR
  i : INT;
  total : INT;
END_VAR
  total := 0;
  FOR i := 1 TO 2 DO
    total := total + twice(x := i);
  END_FOR;
  i := 0;
END_PROGRAM
";

/// The line of the entry stop, then the line of the stop after each of
/// `steps` requests for `command`.
fn lines_when_stepping(source: &str, command: &str, steps: i64) -> Vec<i64> {
    let container = write_container(&compile_to_container(source));
    let path = container.path().to_string_lossy().into_owned();
    let mut requests = vec![
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path, "stopOnEntry": true}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "stackTrace",
               "arguments": {"threadId": 1}}),
    ];
    requests.extend((0..steps).flat_map(|step| {
        [
            json!({"seq": 5 + 2 * step, "type": "request", "command": command,
                   "arguments": {"threadId": 1}}),
            json!({"seq": 6 + 2 * step, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
        ]
    }));
    requests.push(json!({"seq": 5 + 2 * steps, "type": "request", "command": "disconnect"}));

    run_dap(&requests)
        .iter()
        .filter(|m| m["type"] == "response" && m["command"] == "stackTrace")
        .map(|m| m["body"]["stackFrames"][0]["line"].as_i64().unwrap())
        .collect()
}

#[test]
fn ironplcvmd_when_step_over_then_each_step_moves_one_line() {
    // Around the loop twice, off the end of the scan and into the next one.
    assert_eq!(
        lines_when_stepping(STEPPING_PROGRAM, "next", 8),
        vec![10, 11, 12, 11, 12, 11, 14, 10, 11]
    );
}

#[test]
fn ironplcvmd_when_step_in_then_visits_the_called_functions_line() {
    // Back in the caller the step stops on the calling line, which has the
    // rest of its work still to do.
    assert_eq!(
        lines_when_stepping(STEPPING_PROGRAM, "stepIn", 5),
        vec![10, 11, 12, 3, 12, 11]
    );
}

/// A state machine that ends its program: each scan runs another arm.
const CASE_PROGRAM: &str = "\
PROGRAM main
VAR
  state : INT;
  a : BOOL;
END_VAR
  CASE state OF
    0:
      a := TRUE;
      state := 1;
    1:
      a := FALSE;
      state := 2;
    2:
      state := 0;
  END_CASE;
END_PROGRAM
";

#[test]
fn ironplcvmd_when_step_over_case_then_visits_only_the_arm_that_runs() {
    // Three scans, one per state. Neither the last line of an arm tested
    // before nor the last line of the CASE is on the way.
    assert_eq!(
        lines_when_stepping(CASE_PROGRAM, "next", 10),
        vec![6, 8, 9, 15, 6, 11, 12, 15, 6, 14, 15]
    );
}

// --- The Variables view: groups per call-stack frame. -----------------------

/// A function block called through two instances, which calls a function and
/// writes a global.
const SCOPES_PROGRAM: &str = "\
FUNCTION twice : INT
VAR_INPUT x : INT; END_VAR
VAR tmp : INT; END_VAR
  tmp := x + x;
  twice := tmp;
END_FUNCTION
FUNCTION_BLOCK COUNTER
VAR_INPUT inc : INT; END_VAR
VAR_IN_OUT calls : INT; END_VAR
VAR_OUTPUT total : INT; END_VAR
VAR_EXTERNAL ticks : INT; END_VAR
VAR last : INT; END_VAR
VAR_TEMP t : INT; END_VAR
  t := inc;
  total := total + inc;
  last := twice(x := t);
  ticks := ticks + 1;
END_FUNCTION_BLOCK
PROGRAM main
VAR a : COUNTER; b : COUNTER; n : INT; END_VAR
  n := 7;
  a(inc := 1, calls := n);
  b(inc := 10, calls := n);
  n := 8;
END_PROGRAM
CONFIGURATION config
  VAR_GLOBAL ticks : INT := 3; END_VAR
  RESOURCE res ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM inst WITH plc_task : main;
  END_RESOURCE
END_CONFIGURATION
";

/// A running `ironplcvmd` that answers one request at a time, so a test can
/// send back the references it was given.
struct Session {
    child: std::process::Child,
    stdout: BufReader<std::process::ChildStdout>,
    seq: i64,
    _container: NamedTempFile,
}

impl Session {
    /// Runs `container` to its first stop at one of `lines`.
    fn stopped_at(container: &Container, lines: &[i64]) -> Session {
        let file = write_container(container);
        let path = file.path().to_string_lossy().into_owned();
        let mut child = Command::new(cargo::cargo_bin!("ironplcvmd"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut session = Session {
            child,
            stdout,
            seq: 0,
            _container: file,
        };
        let breakpoints: Vec<Value> = lines.iter().map(|line| json!({"line": line})).collect();
        session.request("initialize", json!({}));
        session.request("launch", json!({"program": path}));
        session.request(
            "setBreakpoints",
            json!({"source": {"path": ""}, "breakpoints": breakpoints}),
        );
        session.request("configurationDone", json!({}));
        session.wait_for(|message| message["event"] == "stopped");
        session
    }

    /// Resumes to the next stop.
    fn resume(&mut self) {
        self.request("continue", json!({"threadId": 1}));
        self.wait_for(|message| message["event"] == "stopped");
    }

    /// Sends a request and returns its response's body.
    fn request(&mut self, command: &str, arguments: Value) -> Value {
        self.seq += 1;
        let request = json!({"seq": self.seq, "type": "request", "command": command,
                             "arguments": arguments});
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin.write_all(&frame(&request)).unwrap();
        stdin.flush().unwrap();
        self.wait_for(|message| message["type"] == "response")["body"].take()
    }

    /// Reads messages up to the first that `wanted` accepts.
    fn wait_for(&mut self, wanted: impl Fn(&Value) -> bool) -> Value {
        loop {
            let message = self.read();
            if wanted(&message) {
                return message;
            }
        }
    }

    fn read(&mut self) -> Value {
        let mut header = String::new();
        self.stdout.read_line(&mut header).unwrap();
        let length: usize = header
            .trim()
            .strip_prefix("Content-Length: ")
            .expect("the server is still running")
            .parse()
            .unwrap();
        self.stdout.read_line(&mut String::new()).unwrap();
        let mut body = vec![0; length];
        self.stdout.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    /// The groups the Variables view shows for the frame of `pou`, each with
    /// its variables as `name=value`, without `Runtime`.
    fn view(&mut self, pou: &str) -> Vec<(String, Vec<String>)> {
        let stack = self.request("stackTrace", json!({"threadId": 1}));
        let frame = stack["stackFrames"]
            .as_array()
            .unwrap()
            .iter()
            .find(|frame| frame["name"] == pou)
            .unwrap_or_else(|| panic!("{pou} has a frame: {stack}"));
        let scopes = self.request("scopes", json!({"frameId": frame["id"]}));
        let mut groups: Vec<(String, Vec<String>)> = scopes["scopes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|scope| {
                let reference = &scope["variablesReference"];
                let body = self.request("variables", json!({"variablesReference": reference}));
                let variables = body["variables"].as_array().unwrap().iter();
                (
                    scope["name"].as_str().unwrap().to_string(),
                    variables
                        .map(|v| {
                            let (name, value) = (v["name"].as_str(), v["value"].as_str());
                            format!("{}={}", name.unwrap(), value.unwrap())
                        })
                        .collect(),
                )
            })
            .collect();
        assert_eq!(groups.pop().unwrap().0, "Runtime");
        groups
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// Groups as [`Session::view`] gives them.
fn groups(expected: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    expected
        .iter()
        .map(|(name, variables)| {
            let variables = variables.iter().map(|v| v.to_string()).collect();
            (name.to_string(), variables)
        })
        .collect()
}

#[test]
fn ironplcvmd_when_paused_in_function_then_shows_its_variables_by_kind() {
    let mut session = Session::stopped_at(&compile_to_container(SCOPES_PROGRAM), &[5]);
    assert_eq!(
        session.view("twice"),
        groups(&[
            ("Locals", &["tmp=2"]),
            ("Inputs", &["x=1"]),
            ("Outputs", &["twice=0"]),
            ("Globals", &["ticks=3"]),
        ])
    );
}

#[test]
fn ironplcvmd_when_caller_selected_then_shows_the_callers_variables() {
    let mut session = Session::stopped_at(&compile_to_container(SCOPES_PROGRAM), &[5]);

    let counter = session.view("COUNTER");
    // `VAR_TEMP` is with the locals, and only `calls` is an in/out.
    assert_eq!(counter[0], groups(&[("Locals", &["last=0", "t=1"])])[0]);
    assert_eq!(counter[1], groups(&[("Inputs", &["inc=1"])])[0]);
    assert_eq!(counter[2], groups(&[("Outputs", &["total=1"])])[0]);
    assert_eq!(counter[3].0, "In/Out");
    assert!(counter[3].1[0].starts_with("calls="));
    assert_eq!(counter[4], groups(&[("Globals", &["ticks=3"])])[0]);

    assert_eq!(
        session.view("main"),
        groups(&[
            ("Locals", &["a=<COUNTER>", "b=<COUNTER>", "n=7"]),
            ("Globals", &["ticks=3"]),
        ])
    );
}

#[test]
fn ironplcvmd_when_block_called_through_two_instances_then_shows_the_one_being_called() {
    // The line after the call of `twice`.
    let mut session = Session::stopped_at(&compile_to_container(SCOPES_PROGRAM), &[17]);
    let first = session.view("COUNTER");
    session.resume();
    let second = session.view("COUNTER");
    // The next scan, in which `a` keeps its own total.
    session.resume();
    let third = session.view("COUNTER");

    assert_eq!(first[0].1, ["last=2", "t=1"]);
    assert_eq!(first[2].1, ["total=1"]);
    assert_eq!(second[0].1, ["last=20", "t=10"]);
    assert_eq!(second[2].1, ["total=10"]);
    assert_eq!(third[0].1, ["last=2", "t=1"]);
    assert_eq!(third[2].1, ["total=2"]);
}

#[test]
fn ironplcvmd_when_called_pous_have_returned_then_their_variables_are_not_shown() {
    let mut session = Session::stopped_at(&compile_to_container(SCOPES_PROGRAM), &[24]);
    assert_eq!(
        session.view("main"),
        groups(&[
            ("Locals", &["a=<COUNTER>", "b=<COUNTER>", "n=7"]),
            ("Globals", &["ticks=5"]),
        ])
    );
}

#[test]
fn ironplcvmd_when_paused_in_method_then_shows_the_methods_variables() {
    let source = "\
FUNCTION_BLOCK Adder
VAR sum : INT; END_VAR
METHOD add : INT
VAR_INPUT amount : INT; END_VAR
VAR before : INT; END_VAR
  before := sum;
  sum := sum + amount;
  add := sum;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR adder1 : Adder; r : INT; END_VAR
  r := adder1.add(amount := 4);
END_PROGRAM
";
    let options = CompilerOptions::from_dialect(Dialect::Codesys);
    let mut session = Session::stopped_at(&compile_with(source, &options), &[8]);
    assert_eq!(
        session.view("add"),
        groups(&[
            ("Locals", &["before=0"]),
            ("Inputs", &["amount=4"]),
            ("Outputs", &["add=0"]),
        ])
    );
}

#[test]
fn ironplcvmd_when_container_has_no_variable_names_then_shows_every_slot() {
    let mut container = compile_to_container(SCOPES_PROGRAM);
    container.debug_section.as_mut().unwrap().var_names.clear();
    let mut session = Session::stopped_at(&container, &[5]);

    let view = session.view("twice");
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].0, "Program");
    assert_eq!(view[0].1[0], "var[0]=3");
}

#[test]
fn ironplcvmd_when_frame_does_not_exist_then_offers_only_runtime() {
    let mut session = Session::stopped_at(&compile_to_container(SCOPES_PROGRAM), &[5]);
    for frame in [-1, 3] {
        let body = session.request("scopes", json!({"frameId": frame}));
        assert_eq!(body["scopes"].as_array().unwrap().len(), 1);
        assert_eq!(body["scopes"][0]["name"], "Runtime");
    }
}

// --- Traps: the session stops where the program failed. ---------------------

/// Runs `source` until it traps and returns the session's messages, with the
/// call stack, variables, a refused `continue` and the `disconnect`.
fn run_until_trap(source: &str) -> Vec<Value> {
    let container = write_container(&compile_to_container(source));
    let path = container.path().to_string_lossy().into_owned();
    run_dap(&[
        json!({"seq": 1, "type": "request", "command": "initialize"}),
        json!({"seq": 2, "type": "request", "command": "launch",
               "arguments": {"program": path}}),
        json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        json!({"seq": 4, "type": "request", "command": "stackTrace",
               "arguments": {"threadId": 1}}),
        json!({"seq": 5, "type": "request", "command": "variables",
               "arguments": {"variablesReference": 3}}),
        json!({"seq": 6, "type": "request", "command": "continue",
               "arguments": {"threadId": 1}}),
        json!({"seq": 7, "type": "request", "command": "disconnect"}),
    ])
}

fn response<'a>(messages: &'a [Value], command: &str) -> &'a Value {
    messages
        .iter()
        .find(|m| m["type"] == "response" && m["command"] == command)
        .unwrap()
}

/// The call stack as `(POU, line)`, innermost first.
fn call_stack(messages: &[Value]) -> Vec<(String, i64)> {
    response(messages, "stackTrace")["body"]["stackFrames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["name"].as_str().unwrap().to_uppercase(),
                f["line"].as_i64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn ironplcvmd_when_program_traps_then_stops_inspects_refuses_continue_and_disconnects() {
    let messages = run_until_trap(
        "PROGRAM main
VAR
  a : INT := 3;
  z : INT;
END_VAR
  a := a + 1;
  a := a / z;
END_PROGRAM
",
    );

    let stopped = messages.iter().find(|m| m["event"] == "stopped").unwrap();
    assert_eq!(stopped["body"]["reason"], "exception");
    assert_eq!(
        stopped["body"]["text"],
        "V4001 - runtime error: divide by zero (task 0, instance 0)"
    );
    assert_eq!(call_stack(&messages), vec![("MAIN".to_string(), 7)]);
    // `a` keeps line 6's result: the failing assignment did not happen.
    let variables = &response(&messages, "variables")["body"]["variables"];
    let a = variables
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "a")
        .unwrap();
    assert_eq!(a["value"], "4");
    assert_eq!(response(&messages, "continue")["success"], false);
    assert_eq!(
        response(&messages, "continue")["message"],
        "requestNotApplicable"
    );
    assert_eq!(response(&messages, "disconnect")["success"], true);
}

#[test]
fn ironplcvmd_when_trap_in_function_then_call_stack_shows_failing_and_calling_lines() {
    let messages = run_until_trap(
        "FUNCTION divide : INT
VAR_INPUT
  n : INT;
  d : INT;
END_VAR
  divide := n / d;
END_FUNCTION

PROGRAM main
VAR
  a : INT := 3;
  z : INT;
END_VAR
  a := divide(n := a, d := z);
  a := a + 1;
END_PROGRAM
",
    );

    assert_eq!(
        call_stack(&messages),
        vec![("DIVIDE".to_string(), 6), ("MAIN".to_string(), 14)]
    );
}

#[test]
fn ironplcvmd_when_trap_in_function_block_then_call_stack_shows_failing_and_calling_lines() {
    let messages = run_until_trap(
        "FUNCTION_BLOCK divider
VAR_INPUT
  d : INT;
END_VAR
VAR
  q : INT;
END_VAR
  q := 1;
  q := q / d;
END_FUNCTION_BLOCK

PROGRAM main
VAR
  fb : divider;
  a : INT;
END_VAR
  fb(d := 0);
  a := a + 1;
END_PROGRAM
",
    );

    assert_eq!(
        call_stack(&messages),
        vec![("DIVIDER".to_string(), 9), ("MAIN".to_string(), 17)]
    );
}

#[test]
fn ironplcvmd_when_trap_in_function_then_each_frame_shows_its_variables_by_kind() {
    let mut session = Session::stopped_at(
        &compile_to_container(
            "FUNCTION divide : INT
VAR_INPUT
  d : INT;
END_VAR
  divide := 10 / d;
END_FUNCTION

PROGRAM main
VAR
  z : INT;
END_VAR
  z := divide(d := z);
END_PROGRAM
",
        ),
        &[],
    );

    assert_eq!(
        session.view("divide"),
        groups(&[("Inputs", &["d=0"]), ("Outputs", &["divide=0"])])
    );
    assert_eq!(session.view("main"), groups(&[("Locals", &["z=0"])]));
}
