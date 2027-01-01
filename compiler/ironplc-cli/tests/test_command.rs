//! End-to-end tests for `ironplcc test` (`specs/design/ironplcc-test.md`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use assert_cmd::assert::Assert;
use assert_cmd::cargo;
use assert_cmd::prelude::*;
use predicates::prelude::*;
use rstest::rstest;
use spec_test_macro::spec_test;
use tempfile::NamedTempFile;

/// Spec-conformance requirements generated from the design docs listed in
/// `ironplc-cli/build.rs`. The completeness meta-test is in
/// `ignore_library.rs`.
#[allow(dead_code)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}

/// The options that compile a TwinCAT program that logs and uses timers.
const TWINCAT: [&str; 6] = [
    "--profile",
    "twincat",
    "--library",
    "Tc2_System",
    "--library",
    "Tc2_Standard",
];

/// Runs `PRG` every 10 ms.
const EVERY_10_MS: &str = "
CONFIGURATION config
    RESOURCE resource1 ON PLC
        TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
        PROGRAM instance1 WITH Fast : PRG;
    END_RESOURCE
END_CONFIGURATION
";

fn resource(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("test")
        .join(name)
}

fn source(text: &str) -> NamedTempFile {
    let mut file = tempfile::Builder::new()
        .suffix(".st")
        .tempfile()
        .expect("a temporary file");
    file.write_all(text.as_bytes()).expect("the source");
    file
}

/// A `PROGRAM PRG` with the variables `vars` and the statements `body`.
fn program(vars: &str, body: &str) -> String {
    format!("PROGRAM PRG\nVAR\n{vars}\nEND_VAR\n{body}\nEND_PROGRAM\n")
}

/// Runs `ironplcc test` on `path` with the TwinCAT options and `args`.
fn test_path(path: &Path, args: &[&str]) -> Assert {
    Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("test")
        .args(TWINCAT)
        .args(args)
        .arg(path)
        .assert()
}

/// Runs `ironplcc test` on the source `text`.
fn test_source(text: &str, args: &[&str]) -> Assert {
    test_path(source(text).path(), args)
}

fn stdout(assert: &Assert) -> String {
    String::from_utf8(assert.get_output().stdout.clone()).expect("UTF-8 output")
}

#[spec_test(REQ_TC_cli_010)]
fn test_when_minutes_of_simulated_time_then_no_wait_and_same_output_each_run() {
    let path = resource("test_command").join("timer_test.st");
    let started = Instant::now();
    let first = stdout(&test_path(&path, &["--duration", "6m"]).success());
    let second = stdout(&test_path(&path, &["--duration", "6m"]).success());

    // Twelve simulated minutes. The limit is far above what they take, so
    // that a loaded computer does not fail the test.
    assert!(started.elapsed().as_secs() < 120);
    assert_eq!(first, second);
    assert_eq!(
        first,
        "[hint] Testing a five-minute timer\n\
         [hint] PASSED: the timer ended on time\n\
         Ran for 360 s of simulated time\n"
    );
}

#[spec_test(REQ_TC_cli_001)]
fn test_when_twincat_project_then_reads_its_tasks_like_compile() {
    // The project's own task runs every 10 ms, so no interval is needed.
    Command::new(cargo::cargo_bin!("ironplcc"))
        .args(["test", "--profile", "twincat", "--duration", "1s"])
        .arg(resource("twincat_task_file_project").join("Plc"))
        .assert()
        .success()
        .stdout("Ran for 1 s of simulated time\n");
}

#[test]
fn test_when_library_ignored_then_runs_like_compile() {
    Command::new(cargo::cargo_bin!("ironplcc"))
        .args(["test", "--profile", "twincat", "--duration", "1s"])
        .args(["--ignore-library", "NotBundledOne"])
        .args(["--ignore-library", "NotBundledTwo"])
        .args(["--freewheeling-interval", "10ms"])
        .arg(resource("twincat_unused_references_project"))
        .assert()
        .success();
}

#[spec_test(REQ_TC_cli_002)]
fn test_when_no_duration_then_refused_with_status_2() {
    test_source(&program("x : INT;", "x := 1;"), &[])
        .code(2)
        .stderr(predicate::str::contains("--duration"));
}

#[spec_test(REQ_TC_cli_004)]
fn test_when_program_does_not_compile_then_fails_as_compile_does() {
    let file = source(&program("x : INT;", "x := missing;"));
    let output = tempfile::tempdir().unwrap();
    let compiled = Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("compile")
        .args(TWINCAT)
        .arg(file.path())
        .arg("-o")
        .arg(output.path().join("out.iplc"))
        .assert()
        .code(1);

    let tested = test_path(
        file.path(),
        &["--duration", "1s", "--freewheeling-interval", "10ms"],
    )
    .code(1)
    .stdout("");

    assert_eq!(tested.get_output().stderr, compiled.get_output().stderr);
}

#[test]
fn test_when_file_does_not_exist_then_status_1_as_compile() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing.st");
    Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("compile")
        .arg(&missing)
        .arg("-o")
        .arg(directory.path().join("out.iplc"))
        .assert()
        .code(1);

    test_path(&missing, &["--duration", "1s"])
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("P6001"));
}

#[spec_test(REQ_TC_cli_005)]
fn test_when_second_program_not_run_by_a_task_then_reported_and_nothing_runs() {
    let text = program("x : INT;", "x := 1;")
        + "PROGRAM OTHER\nVAR\n  y : INT;\nEND_VAR\n  y := 1;\nEND_PROGRAM\n"
        + EVERY_10_MS;
    test_source(&text, &["--duration", "1s"])
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("P9999"));
}

/// A program that logs each of its scans.
fn logs_each_scan() -> String {
    program(
        "scan : DINT;\n r : DINT;",
        "scan := scan + 1;\n r := ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'scan %s', DINT_TO_STRING(scan));",
    )
}

#[spec_test(REQ_TC_cli_011)]
fn test_when_duration_a_multiple_of_interval_then_scan_due_at_the_end_does_not_run() {
    // Due at 0, 10 and 20 ms, and not at 30 ms.
    test_source(&(logs_each_scan() + EVERY_10_MS), &["--duration", "30ms"])
        .success()
        .stdout("[hint] scan 1\n[hint] scan 2\n[hint] scan 3\nRan for 0.03 s of simulated time\n");
}

#[spec_test(REQ_TC_cli_012)]
fn test_when_task_has_no_interval_and_none_given_then_status_2_names_option() {
    test_source(&logs_each_scan(), &["--duration", "30ms"])
        .code(2)
        .stdout("")
        .stderr(predicate::str::contains("--freewheeling-interval"));
}

#[test]
fn test_when_named_task_has_no_interval_then_error_names_task() {
    let configuration = EVERY_10_MS.replace("INTERVAL := T#10ms, ", "");
    test_source(
        &(logs_each_scan() + &configuration),
        &["--duration", "30ms"],
    )
    .code(2)
    .stderr(predicate::str::contains("Task Fast has no interval"));
}

#[spec_test(REQ_TC_cli_013)]
fn test_when_freewheeling_interval_then_applies_only_to_task_with_no_interval() {
    let args = ["--duration", "30ms", "--freewheeling-interval", "15ms"];

    let without = stdout(&test_source(&logs_each_scan(), &args).success());
    let with = stdout(&test_source(&(logs_each_scan() + EVERY_10_MS), &args).success());

    assert_eq!(without.matches("scan").count(), 2);
    assert_eq!(with.matches("scan").count(), 3);
}

#[spec_test(REQ_TC_cli_024)]
#[rstest]
#[case::error("ADSLOG_MSGTYPE_ERROR", "error")]
#[case::warning("ADSLOG_MSGTYPE_WARN", "warning")]
#[case::hint("ADSLOG_MSGTYPE_HINT", "hint")]
#[case::log("ADSLOG_MSGTYPE_LOG", "log")]
#[case::none("0", "log")]
#[case::error_with_box("ADSLOG_MSGTYPE_ERROR OR ADSLOG_MSGTYPE_MSGBOX", "error")]
#[case::error_and_hint("ADSLOG_MSGTYPE_HINT OR ADSLOG_MSGTYPE_ERROR", "error")]
fn test_when_message_type_then_its_severity(#[case] mask: &str, #[case] severity: &str) {
    let text = program("r : DINT;", &format!("r := ADSLOGSTR({mask}, 'text', '');")) + EVERY_10_MS;
    test_source(&text, &["--duration", "1ms"])
        .success()
        .stdout(predicate::str::starts_with(format!("[{severity}] text\n")));
}

#[spec_test(REQ_TC_cli_020)]
fn test_when_message_has_argument_then_replaces_first_mark() {
    let body = "r := ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'a %s b %s', 'x%s');
        r := ADSLOGSTR(ADSLOG_MSGTYPE_ERROR, 'no mark', 'unused');";
    test_source(
        &(program("r : DINT;", body) + EVERY_10_MS),
        &["--duration", "1ms"],
    )
    .success()
    .stdout("[hint] a x%s b %s\n[error] no mark\nRan for 0.001 s of simulated time\n");
}

#[spec_test(REQ_TC_cli_022)]
fn test_when_message_has_line_break_then_one_line() {
    let body = "r := ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'one$R$Ntwo', '');";
    test_source(
        &(program("r : DINT;", body) + EVERY_10_MS),
        &["--duration", "1ms"],
    )
    .success()
    .stdout(predicate::str::starts_with("[hint] one\\r\\ntwo\n"));
}

/// Logs in scan 1 and twice in scan 2, which then divides by zero.
fn traps_in_second_scan() -> String {
    program(
        "scan : DINT;\n zero : DINT;\n r : DINT;",
        "scan := scan + 1;
        r := ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'scan %s', DINT_TO_STRING(scan));
        IF scan = 2 THEN
            r := ADSLOGSTR(ADSLOG_MSGTYPE_WARN, 'dividing', '');
            r := 1 / zero;
        END_IF;",
    ) + EVERY_10_MS
}

#[spec_test(REQ_TC_cli_021)]
fn test_when_scan_traps_then_its_messages_printed_in_order() {
    let output = stdout(&test_source(&traps_in_second_scan(), &["--duration", "1s"]).code(1));

    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(
        lines[..3],
        ["[hint] scan 1", "[hint] scan 2", "[warning] dividing"]
    );
}

#[spec_test(REQ_TC_cli_030)]
fn test_when_program_traps_then_run_ends_before_duration() {
    test_source(&traps_in_second_scan(), &["--duration", "1s"])
        .code(1)
        .stdout(predicate::str::contains("scan 3").not());
}

#[spec_test(REQ_TC_cli_031)]
fn test_when_program_traps_then_last_line_gives_time_code_and_task() {
    let output = stdout(&test_source(&traps_in_second_scan(), &["--duration", "1s"]).code(1));

    assert_eq!(
        output.lines().last(),
        Some(
            "Stopped after 0.01 s of simulated time: V4001 - divide by zero \
             (task 0 Fast, instance 0)"
        )
    );
}

#[spec_test(REQ_TC_cli_023)]
fn test_when_scan_logs_more_than_kept_then_says_how_many_lost() {
    let body = "FOR i := 1 TO 131 DO
            r := ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'm%s', DINT_TO_STRING(i));
        END_FOR;";
    let text = program("i : DINT;\n r : DINT;", body) + EVERY_10_MS;

    let output = stdout(&test_source(&text, &["--duration", "1ms"]).success());

    let lines: Vec<&str> = output.lines().collect();
    assert!(lines[0].starts_with("3 message(s) lost here"));
    assert_eq!(lines[1], "[hint] m4");
    assert_eq!(lines[128], "[hint] m131");
    assert_eq!(lines.len(), 130);
}

#[test]
fn test_when_many_scans_log_then_every_message_printed_once() {
    // 300 messages over 300 scans go round the buffer more than twice.
    let output =
        stdout(&test_source(&(logs_each_scan() + EVERY_10_MS), &["--duration", "3s"]).success());

    let mut expected: Vec<String> = (1..=300).map(|n| format!("[hint] scan {n}")).collect();
    expected.push("Ran for 3 s of simulated time".to_string());
    assert_eq!(output.lines().collect::<Vec<_>>(), expected);
}

#[test]
fn test_when_program_uses_no_library_then_prints_only_closing_line() {
    let file = source(&program("x : INT;", "x := 1;"));
    Command::new(cargo::cargo_bin!("ironplcc"))
        .args(["test", "--duration", "1s", "--freewheeling-interval", "1ms"])
        .arg(file.path())
        .assert()
        .success()
        .stdout("Ran for 1 s of simulated time\n");
}

#[spec_test(REQ_TC_cli_040)]
fn test_when_scan_never_finishes_then_stops_with_v4010() {
    let text = program(
        "r : DINT;",
        "r := ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'before', '');
        WHILE TRUE DO
            r := r + 1;
        END_WHILE;",
    ) + EVERY_10_MS;
    test_source(&text, &["--duration", "1s", "--fuel-per-scan", "1000"])
        .code(1)
        .stdout(predicate::str::starts_with(
            "[hint] before\nStopped after 0 s of simulated time: V4010",
        ))
        .stdout(predicate::str::contains("--fuel-per-scan"));
}

#[test]
fn test_when_scans_use_less_than_fuel_each_then_fuel_is_not_a_total() {
    // Each scan makes about 100 jumps, and 100 scans far more than 1000.
    let text = program(
        "i : DINT;\n n : DINT;",
        "FOR i := 1 TO 100 DO\n n := n + 1;\n END_FOR;",
    ) + EVERY_10_MS;
    test_source(&text, &["--duration", "1s", "--fuel-per-scan", "1000"]).success();
}

/// Every exit status, for each way to reach it (REQ-TC-cli-032). The tests
/// above reach 1 for a project that does not compile and 2 for a missing
/// `--freewheeling-interval`.
#[spec_test(REQ_TC_cli_032)]
fn test_when_run_completes_or_traps_then_status_0_or_1() {
    // A message of error severity, as a failed test writes, changes nothing.
    let failed = program(
        "r : DINT;",
        "r := ADSLOGSTR(ADSLOG_MSGTYPE_ERROR, 'FAILED: a test', '');",
    ) + EVERY_10_MS;
    test_source(&failed, &["--duration", "1ms"]).code(0);
    test_source(&traps_in_second_scan(), &["--duration", "1s"]).code(1);
}

#[cfg(target_os = "linux")]
#[test]
fn test_when_output_cannot_be_written_then_status_2() {
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let file = source(&(logs_each_scan() + EVERY_10_MS));
    Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("test")
        .args(TWINCAT)
        .args(["--duration", "1s"])
        .arg(file.path())
        .stdout(full)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Unable to write output"));
}
