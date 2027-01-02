//! The profile `ironplcc` uses for a TwinCAT project when the command names
//! none (`specs/design/twincat-project-discovery.md`, ADR-0095).
//!
//! The fixture is a solution whose `MAIN` calls `BOOL_TO_STRING` and that
//! references no library, so only TwinCAT's base set declares it.

use std::path::PathBuf;
use std::process::Command;

use assert_cmd::assert::Assert;
use assert_cmd::cargo;
use assert_cmd::prelude::*;
use predicates::prelude::*;
use spec_test_macro::spec_test;

#[allow(dead_code)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}

fn solution() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("test")
        .join("twincat_builtins_solution")
}

/// Runs `ironplcc` with `args` on the fixture.
fn ironplcc(args: &[&str]) -> Assert {
    Command::new(cargo::cargo_bin!("ironplcc"))
        .args(args)
        .arg(solution())
        .assert()
}

/// REQ-TPD-cli-008: a TwinCAT project is read with the `twincat` profile when
/// the command names none, and an option for one part of a profile changes
/// only that part.
#[spec_test(REQ_TPD_cli_008)]
fn cli_spec_req_tpd_008_twincat_project_uses_twincat_profile() {
    let output_dir = tempfile::tempdir().unwrap();
    let output = output_dir.path().join("main.iplc");

    ironplcc(&["check"]).success();
    ironplcc(&["compile", "--output", output.to_str().unwrap()]).success();

    // The user's profile wins, even the default one.
    ironplcc(&["check", "--profile", "iec61131-3-ed2"])
        .failure()
        .stderr(predicate::str::contains("BOOL_TO_STRING"));

    // The dialect is replaced and the base set stays TwinCAT's.
    ironplcc(&["check", "--dialect", "codesys"]).success();
    // The base set is replaced.
    ironplcc(&["check", "--base-set", "iec61131-3-ed2"])
        .failure()
        .stderr(predicate::str::contains("BOOL_TO_STRING"));
}

#[test]
fn check_when_not_twincat_project_and_no_profile_then_default_profile() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.st"),
        "PROGRAM main VAR s : STRING; END_VAR s := BOOL_TO_STRING(TRUE); END_PROGRAM",
    )
    .unwrap();

    Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("check")
        .arg(dir.path())
        .assert()
        .failure()
        .stderr(predicate::str::contains("BOOL_TO_STRING"));
}

const CALLS_BOOL_TO_STRING: &str =
    "PROGRAM main VAR s : STRING; END_VAR // comment\n s := BOOL_TO_STRING(TRUE); END_PROGRAM";

/// REQ-PC-cli-001: `check` and `compile` read the project's `ironplc.toml`,
/// also for one file below it, and the command line replaces what it names.
#[spec_test(REQ_PC_cli_001)]
fn cli_spec_req_pc_001_commands_read_configuration_file() {
    let dir = tempfile::tempdir().unwrap();
    let pous = dir.path().join("POUs");
    std::fs::create_dir(&pous).unwrap();
    let main = pous.join("main.st");
    std::fs::write(&main, CALLS_BOOL_TO_STRING).unwrap();
    let configuration = dir.path().join("ironplc.toml");
    std::fs::write(&configuration, "profile = \"twincat\"").unwrap();
    let output = dir.path().join("main.iplc");
    let output = output.to_str().unwrap();
    let run = |args: &[&str], path: &std::path::Path| {
        Command::new(cargo::cargo_bin!("ironplcc"))
            .args(args)
            .arg(path)
            .assert()
    };

    for path in [dir.path(), main.as_path()] {
        run(&["check"], path).success();
        run(&["compile", "--output", output], path).success();
        run(&["check", "--profile", "iec61131-3-ed2"], path).failure();
        // Only the base set is replaced, so the comment is still accepted.
        run(&["check", "--base-set", "iec61131-3-ed2"], path)
            .failure()
            .stderr(predicate::str::contains("P0004").not())
            .stderr(predicate::str::contains("BOOL_TO_STRING"));
    }

    std::fs::write(&configuration, "profile = \"beckhoff\"").unwrap();
    for args in [&["check"][..], &["compile", "--output", output]] {
        run(args, dir.path())
            .failure()
            .stderr(predicate::str::contains("P6014"));
    }
}

/// `ironplcc` reads a TwinCAT project without writing to it.
#[test]
fn check_when_twincat_project_has_no_configuration_then_none_created() {
    ironplcc(&["check"]).success();

    assert!(!solution().join("ironplc.toml").exists());
}
