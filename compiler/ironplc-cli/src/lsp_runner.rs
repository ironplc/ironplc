//! VM session management for the LSP server.
//!
//! Provides compile-and-run functionality so the VS Code extension can
//! execute IEC 61131-3 programs and show the recent values of their
//! variables. The session persists variable state across step calls, matching
//! the playground's stepping model.

use std::io::Cursor;
use std::time::Duration;

use ironplc_analyzer::stages::analyze;
use ironplc_analyzer::CleanAnalysis;
use ironplc_cli_support::clock::InstantClock;
use ironplc_cli_support::variable_history::{
    HistoryId, ProgramHistory, VariableHistory, VariableHistoryArguments, VariableList,
};
use ironplc_codegen::compile as codegen_compile;
use ironplc_container::Container;
use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_parser::options::CompilerOptions;
use ironplc_sources::{parse_source, FileType};
use ironplc_vm::{FaultLocation, Vm, VmBuffers};
use ironplc_vm_variables::ScanNumber;
use serde::{Deserialize, Serialize};

/// The error of a request that needs a program when none is loaded.
pub(crate) const NO_PROGRAM: &str = "No program loaded. Send ironplc/run first.";

/// Whether a run, step or stop operation succeeded, and if not, why.
///
/// It holds no variables (`REQ-VH-cli-007`): `ironplc/variableHistory` answers
/// with those that a client asks for.
#[derive(Debug, Serialize, Deserialize)]
pub struct RunResult {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RunResult {
    pub(crate) fn succeeded() -> Self {
        RunResult {
            ok: true,
            error: None,
        }
    }

    pub(crate) fn failed(error: impl Into<String>) -> Self {
        RunResult {
            ok: false,
            error: Some(error.into()),
        }
    }

    /// The result of loading a program that did not compile.
    fn did_not_compile(diagnostics: &[Diagnostic]) -> Self {
        let descriptions: Vec<_> = diagnostics.iter().map(|d| d.description()).collect();
        Self::failed(descriptions.join("; "))
    }
}

/// Persistent state for step-through execution.
///
/// Holds the loaded program and the VM's buffers, so variables persist across
/// calls to [`VmRunner::step`], and the values of the latest scans.
pub struct VmRunner {
    container: Container,
    bufs: VmBuffers,
    history: ProgramHistory,
    scan_count: u64,
    cycle_time_us: u64,
    faulted: bool,
}

impl VmRunner {
    /// Compile source code and create a new runner session.
    ///
    /// Runs the init function once so initial values are applied to the
    /// variable buffer, and records them as the start of the history
    /// `history_id`.
    pub fn load(
        source: &str,
        cycle_time_us: u64,
        options: &CompilerOptions,
        history_id: HistoryId,
    ) -> Result<Self, RunResult> {
        let container = compile(source, options)?;

        // Run init to apply initial values
        let mut bufs = VmBuffers::from_container(&container);
        let trap = match Vm::new().load(&container, &mut bufs) {
            Ok(ready) => ready
                .start()
                .map(|running| running.stop())
                .err()
                .map(|ctx| ctx.trap),
            Err(trap) => Some(trap),
        };
        if let Some(trap) = trap {
            return Err(RunResult::failed(format!("VM init trap: {trap}")));
        }

        let history = ProgramHistory::new(history_id, &container, &bufs)
            .map_err(|e| RunResult::failed(format!("Failed to record variables: {e}")))?;

        Ok(VmRunner {
            container,
            bufs,
            history,
            scan_count: 0,
            cycle_time_us,
            faulted: false,
        })
    }

    /// Execute N scan cycles within the session.
    ///
    /// Variable values persist between calls. Uses `resume()` to skip
    /// re-initialization.
    pub fn step(&mut self, scans: u32) -> RunResult {
        if self.faulted {
            return RunResult::failed("Session is faulted. Load a new program to restart.");
        }

        let result = self.run_scans(scans);
        self.faulted = !result.ok;
        result
    }

    /// Runs scan cycles, and records each one that completes.
    fn run_scans(&mut self, scans: u32) -> RunResult {
        let mut running = match Vm::new().load(&self.container, &mut self.bufs) {
            Ok(ready) => ready.resume(self.scan_count),
            Err(trap) => return RunResult::failed(format!("VM trap: {trap}")),
        };

        let mut execution_clock = InstantClock::new();
        for _ in 0..scans {
            let uptime = Duration::from_micros(running.scan_count() * self.cycle_time_us);
            if let Err(ctx) = running.run_round(uptime, &mut execution_clock) {
                let faulted = running.fault(ctx);
                return RunResult::failed(format!(
                    "VM trap: {} ({})",
                    faulted.trap(),
                    FaultLocation::new(&self.container, faulted.task_id(), faulted.instance_id())
                ));
            }
            // When no task was due, no scan ran, and the history has this one.
            self.history
                .record(&running, ScanNumber::new(running.scan_count()), uptime);
        }

        self.scan_count = running.scan_count();
        running.stop();
        RunResult::succeeded()
    }

    /// The variables of the program.
    pub fn variable_list(&self) -> VariableList {
        self.history.list()
    }

    /// The current values of the variables that `arguments` names, and what
    /// they were in the latest scans.
    pub fn variable_history(&self, arguments: &VariableHistoryArguments) -> VariableHistory {
        self.history.recent(&self.bufs, arguments)
    }
}

/// Compiles IEC 61131-3 source, and reads the container back from the bytes an
/// `.iplc` file of it would hold, which is what the other hosts of the VM run.
fn compile(source: &str, options: &CompilerOptions) -> Result<Container, RunResult> {
    let file_type = FileType::from_content(source);
    let library = parse_source(file_type, source, &FileId::default(), options)
        .map_err(|diagnostic| RunResult::did_not_compile(&[diagnostic]))?;

    let (library, context) = analyze(&[&library], options)
        .map_err(|diagnostics| RunResult::did_not_compile(&diagnostics))?;

    let analysis = CleanAnalysis::new(&library, &context).map_err(RunResult::did_not_compile)?;

    let program = ironplc_lowering::lower(&analysis)
        .map_err(|diagnostics| RunResult::did_not_compile(&diagnostics))?;

    let container = codegen_compile(&program, &ironplc_codegen::EmptyLookup)
        .map_err(|diagnostic| RunResult::did_not_compile(&[diagnostic]))?;

    let mut bytes = Vec::new();
    container
        .write_to(&mut bytes)
        .map_err(|e| RunResult::failed(format!("Failed to serialize bytecode: {e}")))?;
    Container::read_from(&mut Cursor::new(&bytes))
        .map_err(|e| RunResult::failed(format!("Failed to load bytecode: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SIMPLE_PROGRAM: &str = "
PROGRAM main
  VAR
    x : DINT;
  END_VAR
  x := 42;
END_PROGRAM
";

    #[test]
    fn load_when_valid_source_then_creates_session() {
        let options = CompilerOptions::default();
        let result = VmRunner::load(SIMPLE_PROGRAM, 100_000, &options, HistoryId::default());
        assert!(result.is_ok());
    }

    #[test]
    fn load_when_invalid_source_then_returns_error() {
        let options = CompilerOptions::default();
        let result = VmRunner::load("INVALID CODE", 100_000, &options, HistoryId::default());
        let error = result.err().unwrap();
        assert!(!error.ok);
        assert!(error.error.is_some());
    }

    #[test]
    fn step_when_one_scan_then_sets_variables() {
        let mut runner = load(SIMPLE_PROGRAM);
        assert!(runner.step(1).ok);
        assert_eq!(value(&runner, "x"), "42");
    }

    /// Counts scans in a variable, and keeps a string and a function block's
    /// state, which are in the data region rather than in a slot.
    const STATEFUL_PROGRAM: &str = "
PROGRAM main
  VAR
    n : DINT;
    text : STRING[10];
    delay : TON;
    done : BOOL;
  END_VAR
  n := n + 1;
  text := CONCAT(text, 'a');
  delay(IN := TRUE, PT := T#300ms);
  done := delay.Q;
END_PROGRAM
";

    /// Divides by zero in its third scan.
    const FAULTING_PROGRAM: &str = "
PROGRAM main
  VAR
    n : DINT;
    q : DINT;
  END_VAR
  n := n + 1;
  q := 10 / (3 - n);
END_PROGRAM
";

    fn load(source: &str) -> VmRunner {
        let options = CompilerOptions::default();
        VmRunner::load(source, 100_000, &options, HistoryId::default()).unwrap()
    }

    /// The value of a variable, as a client gets it.
    fn value(runner: &VmRunner, name: &str) -> String {
        let arguments = serde_json::from_value(json!({ "evaluateNames": [name] })).unwrap();
        let history = serde_json::to_value(runner.variable_history(&arguments)).unwrap();
        history["variables"][0]["value"].as_str().unwrap().into()
    }

    #[test]
    fn step_when_called_again_then_continues_from_the_state_it_left() {
        let mut runner = load(STATEFUL_PROGRAM);

        runner.step(2);
        assert_eq!(value(&runner, "n"), "2");
        assert_eq!(value(&runner, "text"), "'aa'");
        assert_eq!(value(&runner, "done"), "FALSE");

        runner.step(2);
        assert_eq!(value(&runner, "n"), "4");
        assert_eq!(value(&runner, "text"), "'aaaa'");
        assert_eq!(value(&runner, "done"), "TRUE");
    }

    #[test]
    fn step_when_scan_faults_then_returns_error_and_keeps_values_at_the_fault() {
        let mut runner = load(FAULTING_PROGRAM);
        assert!(runner.step(2).ok);

        let result = runner.step(1);

        assert!(!result.ok);
        assert!(result.error.unwrap().starts_with("VM trap: "));
        assert_eq!(value(&runner, "n"), "3");
    }

    #[test]
    fn step_when_faulted_then_returns_error_and_runs_no_scan() {
        let mut runner = load(FAULTING_PROGRAM);
        runner.step(3);

        let result = runner.step(1);

        assert!(!result.ok);
        assert!(result.error.unwrap().contains("Session is faulted"));
        assert_eq!(value(&runner, "n"), "3");
    }
}
