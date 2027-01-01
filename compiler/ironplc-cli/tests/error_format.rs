//! `--error-format`: what each format writes and where.

use assert_cmd::cargo;
use assert_cmd::prelude::*;
use ironplc_test::shared_resource_path;
use rstest::rstest;
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Runs `ironplcc <args> --error-format sarif <file>`.
fn run_sarif(args: &[&str], file: PathBuf) -> Output {
    Command::new(cargo::cargo_bin!("ironplcc"))
        .args(args)
        .args(["--error-format", "sarif"])
        .arg(file)
        .output()
        .unwrap()
}

/// Asserts that `log` is valid by the schema OASIS publishes at
/// <https://github.com/oasis-tcs/sarif-spec/blob/main/sarif-2.1/schema/sarif-schema-2.1.0.json>.
fn assert_valid_sarif(log: &Value) {
    let schema = include_str!("../resources/test/sarif/sarif-schema-2.1.0.json");
    let schema: Value = serde_json::from_str(schema).unwrap();
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap();
    let errors: Vec<String> = validator.iter_errors(log).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

#[rstest]
#[case::syntax(shared_resource_path("first_steps_syntax_error.st"), "P0002", true)]
#[case::semantic(shared_resource_path("first_steps_semantic_error.st"), "P2006", true)]
#[case::missing_file(PathBuf::from("does/not/exist.st"), "P6001", false)]
fn check_when_sarif_and_problems_then_valid_log_on_stdout(
    #[case] file: PathBuf,
    #[case] code: &str,
    #[case] has_region: bool,
) {
    let output = run_sarif(&["check"], file);

    assert_eq!(output.status.code(), Some(1));
    let log: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_valid_sarif(&log);
    let result = &log["runs"][0]["results"][0];
    assert_eq!(result["ruleId"], code);
    let location = &result["locations"][0]["physicalLocation"];
    assert_eq!(location.get("region").is_some(), has_region);
    // The problems are not repeated as text.
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("Check failed with"));
    assert!(!stderr.contains(code));
}

/// A log stays readable by a program when the user also asks for logging.
#[test]
fn check_when_sarif_and_verbose_then_stdout_is_only_the_log() {
    let file = shared_resource_path("first_steps_semantic_error.st");
    let output = run_sarif(&["-vvvv", "check"], file);

    assert_valid_sarif(&serde_json::from_slice(&output.stdout).unwrap());
}

#[test]
fn check_when_sarif_and_no_problems_then_no_output() {
    let output = run_sarif(&["check"], shared_resource_path("first_steps.st"));

    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn compile_when_sarif_and_problems_then_valid_log_and_no_container() {
    let dir = tempfile::tempdir().unwrap();
    let container = dir.path().join("out.iplc");
    let file = shared_resource_path("first_steps_semantic_error.st");
    let output = run_sarif(&["compile", "-o", container.to_str().unwrap()], file);

    assert_eq!(output.status.code(), Some(1));
    assert_valid_sarif(&serde_json::from_slice(&output.stdout).unwrap());
    assert!(!container.exists());
}

#[test]
fn check_when_text_then_same_as_default() {
    let file = shared_resource_path("first_steps_semantic_error.st");
    let run = |args: &[&str]| {
        let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));
        cmd.arg("check").args(args).arg(&file).assert().failure()
    };

    let (default, text) = (run(&[]), run(&["--error-format", "text"]));
    assert_eq!(default.get_output(), text.get_output());
    assert!(text.get_output().stdout.is_empty());
}
