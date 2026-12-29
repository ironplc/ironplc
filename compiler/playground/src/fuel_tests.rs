//! Tests that fuel stops a program that never finishes a scan, in each of the
//! playground's run paths, instead of freezing the browser tab.

use super::{
    compile, load_program, reset_session, run, run_source, step, CompileResult, RunResult,
    RunSourceResult, StepResult,
};

/// Loops forever in every scan.
const ENDLESS_LOOP: &str = "
PROGRAM main
  VAR
    spin : DINT;
  END_VAR
  WHILE TRUE DO
    spin := spin + 1;
  END_WHILE;
END_PROGRAM
";

/// A loop of 100,000 passes per scan: heavy, but far inside the allowance.
const HEAVY_LOOP: &str = "
PROGRAM main
  VAR
    count : DINT;
    i : DINT;
  END_VAR
  FOR i := 1 TO 100000 DO
    count := count + 1;
  END_FOR;
END_PROGRAM
";

#[test]
fn run_when_endless_loop_then_out_of_fuel() {
    let compiled: CompileResult = serde_json::from_str(&compile(ENDLESS_LOOP, "", "", "")).unwrap();

    let result: RunResult = serde_json::from_str(&run(&compiled.bytecode.unwrap(), 1)).unwrap();

    assert!(!result.ok);
    assert_eq!(result.scans_completed, 0);
    assert_eq!(result.error.unwrap().code.as_deref(), Some("V4010"));
}

#[test]
fn run_source_when_endless_loop_then_out_of_fuel() {
    let result: RunSourceResult =
        serde_json::from_str(&run_source(ENDLESS_LOOP, 3, "", "", "")).unwrap();

    assert!(!result.ok);
    assert_eq!(result.error.unwrap().code.as_deref(), Some("V4010"));
}

/// Loops forever from its third scan on.
const ENDLESS_FROM_THIRD_SCAN: &str = "
PROGRAM main
  VAR
    count : DINT;
    spin : DINT;
  END_VAR
  count := count + 1;
  IF count >= 3 THEN
    WHILE TRUE DO
      spin := spin + 1;
    END_WHILE;
  END_IF;
END_PROGRAM
";

#[test]
fn run_source_when_later_scan_loops_forever_then_stops_in_that_scan() {
    // Asked for many scans, the run still stops in the scan that loops: each
    // scan gets its own allowance, so the others' do not add up behind it.
    let result: RunSourceResult =
        serde_json::from_str(&run_source(ENDLESS_FROM_THIRD_SCAN, 1000, "", "", "")).unwrap();

    assert!(!result.ok);
    assert_eq!(result.scans_completed, 2);
    assert_eq!(result.error.unwrap().code.as_deref(), Some("V4010"));
}

#[test]
fn run_source_when_heavy_loop_then_completes_within_fuel() {
    let result: RunSourceResult =
        serde_json::from_str(&run_source(HEAVY_LOOP, 3, "", "", "")).unwrap();

    assert!(result.ok, "{:?}", result.error);
    assert_eq!(result.scans_completed, 3);
}

#[test]
fn step_when_endless_loop_then_out_of_fuel_and_session_faulted() {
    reset_session();
    let loaded: StepResult =
        serde_json::from_str(&load_program(ENDLESS_LOOP, 1000, "", "", "")).unwrap();
    assert!(loaded.ok);

    let stepped: StepResult = serde_json::from_str(&step(1)).unwrap();
    assert!(!stepped.ok);
    assert_eq!(stepped.error.unwrap().code.as_deref(), Some("V4010"));

    // The faulted session refuses further steps until it is reset.
    let again: StepResult = serde_json::from_str(&step(1)).unwrap();
    assert!(!again.ok);
    reset_session();
}

#[test]
fn step_when_called_repeatedly_then_each_scan_gets_fresh_fuel() {
    reset_session();
    let loaded: StepResult =
        serde_json::from_str(&load_program(HEAVY_LOOP, 1000, "", "", "")).unwrap();
    assert!(loaded.ok);

    for _ in 0..3 {
        let stepped: StepResult = serde_json::from_str(&step(1)).unwrap();
        assert!(stepped.ok, "{:?}", stepped.error);
    }
    reset_session();
}
