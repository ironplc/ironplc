//! A TwinCAT project's task file (`.TcTTO`) from the command line to the VM
//! (`specs/design/twincat-task-files.md`).
//!
//! The fixture is a project whose `.plcproj` lists a task file, `PlcTask`,
//! that runs `MAIN` every 10 ms at priority 20, and `MAIN`, which counts its
//! scans.

use std::fs::File;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use assert_cmd::cargo;
use assert_cmd::prelude::*;
use ironplc_container::{Container, TaskType};
use ironplc_vm::{AdvanceOutcome, Clock, Vm, VmBuffers};
use predicates::prelude::*;

/// The fixture project's folder.
fn project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("test")
        .join("twincat_task_file_project")
        .join("Plc")
}

/// A clock that never moves: the test drives time with `advance_to`.
struct ZeroClock;

impl Clock for ZeroClock {
    fn now(&mut self) -> Duration {
        Duration::ZERO
    }
}

#[test]
fn check_when_project_lists_task_file_then_ok() {
    Command::new(cargo::cargo_bin!("ironplcc"))
        .args(["check", "--profile", "twincat"])
        .arg(project())
        .assert()
        .success()
        .stdout(predicate::str::is_empty());
}

#[test]
fn check_when_task_file_named_directly_then_p6013() {
    Command::new(cargo::cargo_bin!("ironplcc"))
        .args(["check", "--profile", "twincat"])
        .arg(project().join("PlcTask.TcTTO"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("P6013"));
}

#[test]
fn compile_when_project_lists_task_file_then_runs_main_at_task_cycle_time(
) -> Result<(), Box<dyn std::error::Error>> {
    let output = tempfile::tempdir()?;
    let container_path = output.path().join("plc.iplc");
    Command::new(cargo::cargo_bin!("ironplcc"))
        .args(["compile", "--profile", "twincat"])
        .arg(project())
        .arg("-o")
        .arg(&container_path)
        .assert()
        .success();

    let container = Container::read_from(&mut File::open(&container_path)?)?;
    let mut bufs = VmBuffers::from_container(&container);
    let mut running = Vm::new()
        .load(&container, &mut bufs)
        .map_err(|trap| format!("{trap}"))?
        .start()
        .map_err(|fault| format!("{:?}", fault.trap))?;

    let tasks: Vec<_> = running.tasks().collect();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].kind, TaskType::Cyclic);
    assert_eq!(tasks[0].interval, Duration::from_millis(10));
    assert_eq!(tasks[0].priority, 20);

    // Due at 0, 10, ..., 90 ms: ten rounds in the first 100 ms.
    let outcome = running
        .advance_to(Duration::from_millis(100), &mut ZeroClock)
        .map_err(|error| format!("{error:?}"))?;
    assert!(matches!(outcome, AdvanceOutcome::Reached { rounds: 10 }));
    assert_eq!(running.scan_count(), 10);

    Ok(())
}
