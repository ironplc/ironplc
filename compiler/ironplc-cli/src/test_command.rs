//! `ironplcc test`: compiles a program and runs it on simulated time
//! (`specs/design/ironplcc-test.md`).
//!
//! The command knows no test framework. It prints what the program logs and
//! says how the run ended.

use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use ironplc_container::{Container, TaskType};
use ironplc_parser::options::CompilerOptions;
use ironplc_sources::LibraryName;
use ironplc_vm::error::Trap;
use ironplc_vm::{
    resolve_cycle_time, AdvanceError, AdvanceOutcome, Clock, FaultLocation, VariableView, Vm,
    VmBuffers,
};
use ironplc_vm_variables::Variables;

use crate::cli;
use crate::log_messages::LogReader;

/// The fuel a scan gets unless `--fuel-per-scan` says otherwise
/// (REQ-TC-cli-040). Simulated time stands still during a scan, so this is
/// what ends a program whose scan never finishes. It is far more than a real
/// scan needs, and takes a few seconds to spend.
pub const DEFAULT_FUEL_PER_SCAN: u64 = 100_000_000;

/// How to run the program.
#[derive(Clone, Copy, Debug)]
pub struct RunOptions {
    /// The simulated time to run for.
    pub duration: Duration,
    /// The interval of a task that declares none.
    pub freewheeling_interval: Option<Duration>,
    /// The taken jumps and calls each scan, and initialization, may make.
    pub fuel_per_scan: u64,
}

/// How a run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunEnd {
    /// The program ran for the whole duration.
    Completed,
    /// The program trapped.
    Trapped,
}

/// Why the command could not do its work.
#[derive(Debug)]
pub enum TestError {
    /// The project does not compile. The problems are printed already.
    DidNotCompile(String),
    /// The program cannot be run as asked, or its output cannot be written.
    InputOutput(String),
}

impl From<io::Error> for TestError {
    fn from(error: io::Error) -> Self {
        TestError::InputOutput(format!("Unable to write output: {error}"))
    }
}

/// Compiles the files at `paths` and runs the program, writing to `out`.
pub fn test(
    paths: &[PathBuf],
    compiler_options: CompilerOptions,
    libraries: &[LibraryName],
    ignored_libraries: &[LibraryName],
    run_options: RunOptions,
    out: &mut dyn Write,
) -> Result<RunEnd, TestError> {
    let container =
        cli::compile_to_container(paths, compiler_options, libraries, ignored_libraries)
            .map_err(TestError::DidNotCompile)?;
    run(container, run_options, out)
}

/// A clock that stands still, so that no task is measured as taking any time.
///
/// The watchdog compares wall time, which a test run never uses
/// (REQ-TC-cli-010): whether a program trips it depends on the computer. Fuel
/// limits a scan instead.
struct StoppedClock;

impl Clock for StoppedClock {
    fn now(&mut self) -> Duration {
        Duration::ZERO
    }
}

/// Runs `container` as `options` says, writing the program's messages and
/// then the closing line to `out`.
fn run(
    mut container: Container,
    options: RunOptions,
    out: &mut dyn Write,
) -> Result<RunEnd, TestError> {
    if resolve_cycle_time(&mut container, options.freewheeling_interval).is_none() {
        return Err(TestError::InputOutput(no_interval(&container)));
    }
    let variables =
        Variables::new(&container).map_err(|error| TestError::InputOutput(error.to_string()))?;
    let mut log = LogReader::new(&variables);

    let mut buffers = VmBuffers::from_container(&container);
    let mut ready = match Vm::new().load(&container, &mut buffers) {
        Ok(ready) => ready,
        Err(trap) => return trapped(out, &trap, Duration::ZERO, None, options),
    };
    ready.set_fuel(Some(options.fuel_per_scan));
    let mut running = match ready.start() {
        Ok(running) => running,
        Err(fault) => {
            let location = FaultLocation::new(&container, fault.task_id, fault.instance_id);
            return trapped(out, &fault.trap, Duration::ZERO, Some(location), options);
        }
    };
    print_new_messages(&mut log, &running, out)?;

    // One round at a time, so that each scan gets its own fuel and its
    // messages are printed before the next one.
    while let Some(due) = running.next_due().filter(|due| *due < options.duration) {
        running.set_fuel(Some(options.fuel_per_scan));
        match running.advance_to(due + Duration::from_micros(1), &mut StoppedClock) {
            Ok(AdvanceOutcome::Reached { .. }) => print_new_messages(&mut log, &running, out)?,
            Ok(AdvanceOutcome::StopRequested) => break,
            Err(AdvanceError::Fault { context, at, .. }) => {
                let faulted = running.fault(context);
                print_new_messages(&mut log, &faulted, out)?;
                let location =
                    FaultLocation::new(&container, faulted.task_id(), faulted.instance_id());
                return trapped(out, faulted.trap(), at, Some(location), options);
            }
            Err(error) => return Err(TestError::InputOutput(format!("{error:?}"))),
        }
    }

    writeln!(
        out,
        "Ran for {} of simulated time",
        Simulated(options.duration)
    )?;
    out.flush()?;
    Ok(RunEnd::Completed)
}

/// The error for a container with a task that has no interval, when the
/// caller gave none (REQ-TC-cli-012).
fn no_interval(container: &Container) -> String {
    let named = container
        .task_table
        .tasks
        .iter()
        .find(|task| task.task_type == TaskType::Freewheeling)
        .and_then(|task| container.task_name(task.task_id));
    let task = match named {
        Some(name) => format!("Task {name} has no interval"),
        None => String::from("The program's task has no interval"),
    };
    format!(
        "{task}, so simulated time cannot advance. Give the time between its scans with \
         --freewheeling-interval, such as --freewheeling-interval 10ms"
    )
}

/// Writes the messages the program logged since the last call, one line each.
fn print_new_messages(
    log: &mut LogReader,
    vm: &impl VariableView,
    out: &mut dyn Write,
) -> Result<(), TestError> {
    let new = log
        .read_new(vm)
        .map_err(|error| TestError::InputOutput(format!("Unable to read messages: {error}")))?;
    if new.lost > 0 {
        writeln!(
            out,
            "{} message(s) lost here: the program logged more in one scan than IronPLC keeps",
            new.lost
        )?;
    }
    for message in new.messages {
        writeln!(out, "{message}")?;
    }
    Ok(())
}

/// Writes the closing line of a run that `trap` ended at simulated time `at`.
fn trapped(
    out: &mut dyn Write,
    trap: &Trap,
    at: Duration,
    location: Option<FaultLocation<'_>>,
    options: RunOptions,
) -> Result<RunEnd, TestError> {
    let at = Simulated(at);
    write!(
        out,
        "Stopped after {at} of simulated time: {} - {trap}",
        trap.v_code()
    )?;
    if let Some(location) = location {
        write!(out, " ({location})")?;
    }
    if *trap == Trap::OutOfFuel {
        write!(
            out,
            ". One scan made {} jumps and calls without finishing. If the program needs more, \
             raise --fuel-per-scan",
            options.fuel_per_scan
        )?;
    }
    writeln!(out)?;
    out.flush()?;
    Ok(RunEnd::Trapped)
}

/// A simulated time, shown in seconds with no trailing zeros, such as `90 s`
/// or `0.01 s`.
struct Simulated(Duration);

impl fmt::Display for Simulated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fraction = format!("{:06}", self.0.subsec_micros());
        let fraction = fraction.trim_end_matches('0');
        write!(f, "{}", self.0.as_secs())?;
        if !fraction.is_empty() {
            write!(f, ".{fraction}")?;
        }
        write!(f, " s")
    }
}

/// Parses a length of time written as whole numbers with units, such as
/// `5m`, `1m30s` or `500us` (REQ-TC-cli-003). It is more than zero.
pub fn parse_duration(text: &str) -> Result<Duration, String> {
    const UNITS: [(&str, u64); 5] = [
        ("us", 1),
        ("ms", 1_000),
        ("s", 1_000_000),
        ("m", 60_000_000),
        ("h", 3_600_000_000),
    ];
    let expected = || {
        String::from("expected a number and a unit (us, ms, s, m or h), such as 500ms, 10s or 5m")
    };

    let mut total: u64 = 0;
    let mut rest = text;
    while !rest.is_empty() {
        let unit_start = rest
            .find(|c: char| !c.is_ascii_digit())
            .ok_or_else(expected)?;
        let (number, after) = rest.split_at(unit_start);
        let unit_end = after
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(after.len());
        let (unit, next) = after.split_at(unit_end);
        let (_, micros) = UNITS
            .iter()
            .find(|(name, _)| *name == unit)
            .ok_or_else(expected)?;
        if number.is_empty() {
            return Err(expected());
        }
        total = number
            .parse::<u64>()
            .ok()
            .and_then(|number| number.checked_mul(*micros))
            .and_then(|part| total.checked_add(part))
            .ok_or("the time is too long")?;
        rest = next;
    }
    if total == 0 {
        return Err(expected() + ", more than zero");
    }
    Ok(Duration::from_micros(total))
}

#[cfg(test)]
#[path = "test_command_tests.rs"]
mod tests;
