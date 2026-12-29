//! VM session management for the LSP server.
//!
//! Provides compile-and-run functionality so the VS Code extension can
//! execute IEC 61131-3 programs and display variable values. The session
//! persists variable state across step calls, matching the playground's
//! stepping model.

use std::io::Cursor;
use std::time::Duration;

use ironplc_analyzer::stages::analyze;
use ironplc_analyzer::CleanAnalysis;
use ironplc_cli_support::clock::InstantClock;
use ironplc_cli_support::variable_history::{
    HistoryId, ProgramHistory, VariableHistory, VariableHistoryArguments, VariableList,
};
use ironplc_codegen::compile as codegen_compile;
use ironplc_container::debug_format::VariableRenderer;
use ironplc_container::Container;
use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_parser::options::CompilerOptions;
use ironplc_sources::{parse_source, FileType};
use ironplc_vm::{FaultLocation, VariableView, Vm, VmBuffers};
use ironplc_vm_variables::ScanNumber;
use serde::{Deserialize, Serialize};

/// The error of a request that needs a program when none is loaded.
pub(crate) const NO_PROGRAM: &str = "No program loaded. Send ironplc/run first.";

/// A variable value read from the VM after execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableInfo {
    pub index: u16,
    pub value: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub type_name: String,
}

/// Result of a run/step operation.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<VariableInfo>,
    pub total_scans: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RunResult {
    /// The result of an operation that succeeded and has no variables to show.
    pub(crate) fn succeeded(total_scans: u64) -> Self {
        RunResult {
            ok: true,
            variables: vec![],
            total_scans,
            error: None,
        }
    }

    /// The result of an operation that failed and has no variables to show.
    pub(crate) fn failed(total_scans: u64, error: impl Into<String>) -> Self {
        RunResult {
            ok: false,
            variables: vec![],
            total_scans,
            error: Some(error.into()),
        }
    }

    /// The result of loading a program that did not compile.
    fn did_not_compile(diagnostics: &[Diagnostic]) -> Self {
        let descriptions: Vec<_> = diagnostics.iter().map(|d| d.description()).collect();
        Self::failed(0, descriptions.join("; "))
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
    /// `history_id`. Returns the runner and initial variable metadata.
    pub fn load(
        source: &str,
        cycle_time_us: u64,
        options: &CompilerOptions,
        history_id: HistoryId,
    ) -> Result<(Self, RunResult), RunResult> {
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
            return Err(RunResult::failed(0, format!("VM init trap: {trap}")));
        }

        let history = ProgramHistory::new(history_id, &container, &bufs)
            .map_err(|e| RunResult::failed(0, format!("Failed to record variables: {e}")))?;

        let runner = VmRunner {
            container,
            bufs,
            history,
            scan_count: 0,
            cycle_time_us,
            faulted: false,
        };

        Ok((runner, RunResult::succeeded(0)))
    }

    /// Execute N scan cycles within the session.
    ///
    /// Variable values persist between calls. Uses `resume()` to skip
    /// re-initialization.
    pub fn step(&mut self, scans: u32) -> RunResult {
        if self.faulted {
            return RunResult::failed(
                self.scan_count,
                "Session is faulted. Load a new program to restart.",
            );
        }

        let result = run_step_scans(
            &self.container,
            &mut self.bufs,
            &mut self.history,
            self.scan_count,
            scans,
            self.cycle_time_us,
        );

        self.scan_count = result.total_scans;
        if !result.ok {
            self.faulted = true;
        }

        result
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

/// Runs scan cycles on an already-prepared [`VmBuffers`], returning a
/// [`RunResult`] with variable snapshots and the total scan count.
///
/// Records each scan that completes in `history`.
fn run_step_scans(
    container: &Container,
    bufs: &mut VmBuffers,
    history: &mut ProgramHistory,
    base_scan_count: u64,
    scans: u32,
    cycle_time_us: u64,
) -> RunResult {
    let mut running = match Vm::new().load(container, bufs) {
        Ok(ready) => ready.resume(base_scan_count),
        Err(trap) => return RunResult::failed(base_scan_count, format!("VM trap: {trap}")),
    };

    let mut execution_clock = InstantClock::new();
    for _ in 0..scans {
        let uptime = Duration::from_micros(running.scan_count() * cycle_time_us);
        if let Err(ctx) = running.run_round(uptime, &mut execution_clock) {
            let total_scans = running.scan_count();
            let faulted = running.fault(ctx);
            let renderer = VariableRenderer::new(container);
            let variables = read_all_variables(&faulted, &renderer);
            return RunResult {
                ok: false,
                variables,
                total_scans,
                error: Some(format!(
                    "VM trap: {} ({})",
                    faulted.trap(),
                    FaultLocation::new(container, faulted.task_id(), faulted.instance_id())
                )),
            };
        }
        // When no task was due, no scan ran, and the history has this one.
        history.record(&running, ScanNumber::new(running.scan_count()), uptime);
    }

    let renderer = VariableRenderer::new(container);
    let variables = read_all_variables(&running, &renderer);
    let total_scans = running.scan_count();
    running.stop();

    RunResult {
        ok: true,
        variables,
        total_scans,
        error: None,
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
        .map_err(|e| RunResult::failed(0, format!("Failed to serialize bytecode: {e}")))?;
    Container::read_from(&mut Cursor::new(&bytes))
        .map_err(|e| RunResult::failed(0, format!("Failed to load bytecode: {e}")))
}

/// Snapshots every variable slot with its debug name, type and formatted value.
///
/// Takes the VM as a [`VariableView`] so a running and a faulted VM share one
/// body: the caller's lifecycle state does not change how a value is read.
///
/// Rendering goes through [`VariableRenderer`], the one place that formats a
/// variable for display (`specs/design/variable-value-rendering.md`), so the
/// run panel agrees with `--dump-vars`, the debugger and the playground.
fn read_all_variables(vm: &dyn VariableView, renderer: &VariableRenderer) -> Vec<VariableInfo> {
    let data_region = vm.data_region();
    (0..vm.num_variables())
        .filter_map(|i| {
            vm.read_variable_raw(ironplc_container::VarIndex::new(i))
                .ok()
                .map(|raw| VariableInfo {
                    index: i,
                    value: renderer.render(i, raw, data_region).text,
                    name: renderer
                        .var(i)
                        .map(|info| info.name.clone())
                        .unwrap_or_default(),
                    type_name: renderer
                        .var(i)
                        .map(|info| info.type_name.clone())
                        .unwrap_or_default(),
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let (_, run_result) = result.unwrap();
        assert!(run_result.ok);
        assert_eq!(run_result.total_scans, 0);
    }

    #[test]
    fn load_when_invalid_source_then_returns_error() {
        let options = CompilerOptions::default();
        let result = VmRunner::load("INVALID CODE", 100_000, &options, HistoryId::default());
        assert!(result.is_err());
        match result {
            Err(err) => {
                assert!(!err.ok);
                assert!(err.error.is_some());
            }
            Ok(_) => unreachable!(),
        }
    }

    #[test]
    fn step_when_one_scan_then_returns_variables() {
        let options = CompilerOptions::default();
        let (mut runner, _) =
            VmRunner::load(SIMPLE_PROGRAM, 100_000, &options, HistoryId::default()).unwrap();
        let result = runner.step(1);
        assert!(result.ok);
        assert_eq!(result.total_scans, 1);
        assert!(!result.variables.is_empty());
        assert_eq!(result.variables[0].name, "x");
        assert_eq!(result.variables[0].value, "42");
    }

    #[test]
    fn step_when_multiple_scans_then_accumulates_count() {
        let options = CompilerOptions::default();
        let (mut runner, _) =
            VmRunner::load(SIMPLE_PROGRAM, 100_000, &options, HistoryId::default()).unwrap();
        runner.step(5);
        let result = runner.step(3);
        assert!(result.ok);
        assert_eq!(result.total_scans, 8);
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
        VmRunner::load(source, 100_000, &options, HistoryId::default())
            .unwrap()
            .0
    }

    fn value<'a>(result: &'a RunResult, name: &str) -> &'a str {
        let variable = result.variables.iter().find(|v| v.name == name);
        &variable.unwrap().value
    }

    #[test]
    fn step_when_called_again_then_continues_from_the_state_it_left() {
        let mut runner = load(STATEFUL_PROGRAM);

        let first = runner.step(2);
        assert_eq!(value(&first, "n"), "2");
        assert_eq!(value(&first, "text"), "'aa'");
        assert_eq!(value(&first, "done"), "FALSE");

        let second = runner.step(2);
        assert_eq!(value(&second, "n"), "4");
        assert_eq!(value(&second, "text"), "'aaaa'");
        assert_eq!(value(&second, "done"), "TRUE");
    }

    #[test]
    fn step_when_scan_faults_then_returns_error_and_values_at_the_fault() {
        let mut runner = load(FAULTING_PROGRAM);
        assert!(runner.step(2).ok);

        let result = runner.step(1);

        assert!(!result.ok);
        assert!(result.error.as_ref().unwrap().starts_with("VM trap: "));
        assert_eq!(value(&result, "n"), "3");
    }

    #[test]
    fn step_when_faulted_then_returns_error_without_variables() {
        let mut runner = load(FAULTING_PROGRAM);
        let fault = runner.step(3);

        let result = runner.step(1);

        assert!(!result.ok);
        assert_eq!(result.total_scans, fault.total_scans);
        assert!(result.error.unwrap().contains("Session is faulted"));
        assert!(result.variables.is_empty());
    }
}
