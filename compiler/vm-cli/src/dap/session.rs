//! A debug session from a satisfied `launch` until the client leaves it.
//!
//! [`run`] starts the VM and hands it to a [`Session`], which alternates
//! between two modes (see `specs/design/debugger-support.md`
//! §"Single-threaded DAP loop (v1)"): while the program is `Running` it drives
//! one round of the VM ([`Session::run_round`]), and otherwise it reads and
//! answers one client request ([`Session::answer`]).
//!
//! Current limitation: a free-running program with no breakpoint and no
//! `scanLimit` scans until the client disconnects — the single-threaded loop
//! cannot service an interactive `pause` (a Phase 6 cut).

use std::io::{self, BufRead, Write};
use std::num::NonZeroU64;
use std::ops::ControlFlow;
use std::time::Duration;

use ironplc_cli_support::variable_history::{HistoryId, ProgramHistory, VariableHistoryArguments};
use ironplc_container::debug_section::DebugSection;
use ironplc_container::Container;
use ironplc_vm::{
    has_freewheeling_task, interval_from_ms, interval_us, resolve_cycle_time, DebuggerHook,
    FaultContext, FaultLocation, PauseReason, RoundOutcome, StepMode, VmBuffers, VmRunning,
    DEFAULT_FREEWHEELING_INTERVAL,
};
use ironplc_vm_variables::ScanNumber;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use super::breakpoints::SourceBreakpoints;
use super::client::Client;
use super::debug_info;
use super::launch::{self, LaunchError};
use super::scopes::Scopes;
use super::state::{self, Command, Phase};
use super::types::{
    Breakpoint, ContinueResponseBody, LaunchRequestArguments, Request, ScopesArguments,
    ScopesResponseBody, SetBreakpointsArguments, SetBreakpointsResponseBody, Source, StackFrame,
    StackTraceResponseBody, StoppedEventBody, Thread, ThreadsResponseBody, VariablesArguments,
    VariablesResponseBody,
};

/// The id of the single synthetic thread the v1 server exposes.
pub(super) const THREAD_ID: i64 = 1;

/// The thread's name when the container records no name for the debuggee's
/// task: an older container, or the implicit task of a program declared
/// without a `CONFIGURATION`.
pub(super) const UNNAMED_THREAD: &str = "plc";

/// Starts the VM for the loaded `container`, answers the `launch` request, and
/// runs the session until it ends.
///
/// The `container` and the buffers sized from it live here so the [`VmRunning`]
/// can borrow them for the remainder of the session.
pub fn run<R: BufRead, W: Write>(
    client: &mut Client<R, W>,
    mut container: Container,
    args: LaunchRequestArguments,
    scan_limit: Option<NonZeroU64>,
    launch_request: &Request,
) -> io::Result<()> {
    // How far program time moves per scan. `run_round_debug` bypasses the
    // scheduler, so this only feeds the uptime system variable -- but that is
    // what timers read, so it decides when a TON elapses. Resolving it before
    // the VM loads the container puts the rate in the task table rather than in
    // this driver, through the same call `run` makes.
    //
    // The fallbacks are this session's policy, not the shared rule: a container
    // naming no rate would otherwise freeze the clock and stop every timer
    // without saying why.
    let freewheeling = has_freewheeling_task(&container);
    let scan_advance = resolve_cycle_time(
        &mut container,
        Some(assumed_freewheeling_interval(args.freewheeling_interval_ms)),
    )
    .filter(|interval| !interval.is_zero())
    .unwrap_or(DEFAULT_FREEWHEELING_INTERVAL);

    // Construct + start the VM. Buffer sizing (operand stack, variable table,
    // data region, and the frame stack from `header.max_call_depth`) is done by
    // `VmBuffers::from_container`, reused from the `ironplcvm` embedding path.
    let mut bufs = VmBuffers::from_container(&container);
    let started = launch::start_vm(&container, &mut bufs).and_then(|running| {
        // A session runs one program, so it has only this one history.
        let history = ProgramHistory::new(HistoryId::default().next(), &container, &running)
            .map_err(|_| LaunchError::NoDebugInfo)?;
        Ok((running, history))
    });
    let (running, history) = match started {
        Ok(started) => started,
        Err(err) => return client.error(launch_request, err.to_string()),
    };

    // Preconditions, buffer sizing, and start all succeeded.
    client.success(launch_request, None)?;
    if freewheeling {
        // Report the rate actually used, not the one requested: an out-of-range
        // or vanishingly small request lands on the fallback above.
        client.event(
            "output",
            output_body("console", &freewheeling_notice(scan_advance)),
        )?;
    }

    let session = Session {
        container: &container,
        running,
        history,
        scopes: Scopes::new(&container),
        breakpoints: SourceBreakpoints::default(),
        phase: Phase::Configuring,
        next_round: NextRound {
            stop_on_entry: args.stop_on_entry,
            ..NextRound::default()
        },
        scan_limit,
        scan_step: Duration::from_micros(interval_us(scan_advance)),
        uptime: Duration::ZERO,
    };
    session.run(client)
}

/// A started program and what the client asked of it.
struct Session<'a> {
    container: &'a Container,
    running: VmRunning<'a>,
    /// What the variables held at the end of the latest scans.
    history: ProgramHistory,
    scopes: Scopes,
    breakpoints: SourceBreakpoints,
    /// The session opens in `Configuring`: the client sets breakpoints and then
    /// sends `configurationDone` to begin the run.
    phase: Phase,
    next_round: NextRound,
    /// The number of scans to terminate after, or `None` for no bound.
    scan_limit: Option<NonZeroU64>,
    /// The step the clock takes per completed scan, in the whole microseconds
    /// the VM counts.
    scan_step: Duration,
    uptime: Duration,
}

impl Session<'_> {
    /// Runs the program and answers requests until the client disconnects or
    /// goes away.
    fn run<R: BufRead, W: Write>(mut self, client: &mut Client<R, W>) -> io::Result<()> {
        loop {
            if self.phase == Phase::Running {
                self.run_round(client)?;
                continue;
            }
            let Some(request) = client.next_request()? else {
                return Ok(());
            };
            if self.answer(client, &request)?.is_break() {
                return Ok(());
            }
        }
    }

    /// Runs the program to the end of the scan, or until it stops before that,
    /// and tells the client when it stopped.
    ///
    /// A completed scan keeps the debugger scanning, so breakpoints re-fire
    /// every cycle and variables evolve across cycles. `scan_limit` bounds a
    /// runaway program: the session terminates once the scan count reaches it.
    ///
    /// A trap stops the session in `Faulted`: the client can inspect the
    /// program where it failed, but not resume it, and only `disconnect` ends
    /// the session.
    fn run_round<R: BufRead, W: Write>(&mut self, client: &mut Client<R, W>) -> io::Result<()> {
        let mut hook = std::mem::take(&mut self.next_round).hook(
            &self.breakpoints,
            self.container.debug_section.as_ref(),
            &self.running,
        );
        match self.running.run_round_debug(self.uptime, &mut hook) {
            Ok(outcome @ (RoundOutcome::Completed | RoundOutcome::PausedAfterScan)) => {
                // The scan ran at the program time before the clock moves on.
                let scan = ScanNumber::new(self.running.scan_count());
                self.history.record(&self.running, scan, self.uptime);
                // Program time moves one cycle per *completed* scan. A round
                // that paused mid-scan ran no cycle, so advancing there would
                // make a timer depend on how the user stepped — the clock would
                // jump a cycle for every breakpoint hit, and the scan after a
                // pause would start late. `PausedAfterScan` did finish its
                // cycle and stops at the boundary, so it counts.
                self.uptime = self.uptime.saturating_add(self.scan_step);
                if self.scan_limit_reached() {
                    self.phase = Phase::Terminated;
                    return client.event("terminated", None);
                }
                // A step ran its cycle out: a scan step, or one off the scan's
                // last line. The boundary itself has no frames to inspect, so
                // run one more round with the landing armed and stop at the
                // first instruction of the new scan.
                self.next_round.land_scan_step = matches!(outcome, RoundOutcome::PausedAfterScan);
                Ok(())
            }
            Ok(RoundOutcome::Paused(reason)) => {
                let dap_reason = match reason {
                    PauseReason::Breakpoint(_) => {
                        self.next_round.suppress_breakpoint = true;
                        "breakpoint"
                    }
                    // A step landing, whether mid-scan or in the landing
                    // round of a step that ran its cycle out.
                    PauseReason::Step => {
                        self.next_round.suppress_breakpoint = true;
                        "step"
                    }
                    PauseReason::Entry => "entry",
                };
                self.phase = Phase::Paused;
                client.event(
                    "stopped",
                    serde_json::to_value(stopped_body(dap_reason)).ok(),
                )
            }
            Err(fault) => {
                self.phase = Phase::Faulted;
                // The stop shows the message only while the client stays on
                // it; the console keeps it, and reaches a client that does
                // not render the stop's text.
                let message = trap_message(self.container, &fault);
                client.event("output", output_body("stderr", &format!("{message}\n")))?;
                client.event(
                    "stopped",
                    serde_json::to_value(trap_stopped_body(message)).ok(),
                )
            }
        }
    }

    /// Whether the launch's `scanLimit` bound (if any) has been reached, so the
    /// session should terminate rather than start another cycle.
    fn scan_limit_reached(&self) -> bool {
        self.scan_limit
            .is_some_and(|limit| self.running.scan_count() >= limit.get())
    }

    /// Answers `request`, and breaks when it ends the session.
    fn answer<R: BufRead, W: Write>(
        &mut self,
        client: &mut Client<R, W>,
        request: &Request,
    ) -> io::Result<ControlFlow<()>> {
        let debug = self.container.debug_section.as_ref();
        let command = Command::from_request(&request.command)
            .filter(|command| state::legal(self.phase, *command));
        let body = match command {
            Some(Command::Disconnect) => {
                client.success(request, None)?;
                return Ok(ControlFlow::Break(()));
            }
            Some(Command::ConfigurationDone) => {
                self.phase = Phase::Running;
                None
            }
            Some(Command::SetBreakpoints) => set_breakpoints(request, debug, &mut self.breakpoints),
            Some(Command::Threads) => serde_json::to_value(ThreadsResponseBody {
                threads: vec![Thread {
                    id: THREAD_ID,
                    name: thread_name(self.container),
                }],
            })
            .ok(),
            Some(Command::StackTrace) => stack_trace_body(&self.running, debug),
            Some(Command::Scopes) => scopes_body(&self.scopes, &self.running, request),
            Some(Command::Variables) => variables_body(&self.scopes, &self.running, request),
            Some(Command::VariableList) => serde_json::to_value(self.history.list()).ok(),
            Some(Command::VariableHistory) => {
                let arguments = request.arguments.as_ref().unwrap_or(&Value::Null);
                match VariableHistoryArguments::deserialize(arguments) {
                    Ok(arguments) => {
                        serde_json::to_value(self.history.recent(&self.running, &arguments)).ok()
                    }
                    Err(error) => {
                        client.error(request, error.to_string())?;
                        return Ok(ControlFlow::Continue(()));
                    }
                }
            }
            Some(Command::Continue) => {
                self.phase = Phase::Running;
                serde_json::to_value(ContinueResponseBody {
                    all_threads_continued: true,
                })
                .ok()
            }
            Some(Command::Next) => self.step(StepMode::Over),
            Some(Command::StepIn) => self.step(StepMode::In),
            Some(Command::StepOut) => self.step(StepMode::Out),
            Some(Command::StepScan) => self.step(StepMode::Scan),
            _ => {
                // Illegal in this phase or an unknown command.
                client.not_applicable(request)?;
                return Ok(ControlFlow::Continue(()));
            }
        };
        client.success(request, body)?;
        Ok(ControlFlow::Continue(()))
    }

    /// Resumes the program for one step, whose response has no body.
    fn step(&mut self, mode: StepMode) -> Option<Value> {
        self.next_round.step = Some(mode);
        self.phase = Phase::Running;
        None
    }
}

/// What the next round, and only that one, does other than run on.
#[derive(Default)]
struct NextRound {
    /// Skips a breakpoint at the location the last round stopped at, so that a
    /// resume makes forward progress instead of re-triggering in place.
    suppress_breakpoint: bool,
    /// Stops before the first instruction of the first scan, which the launch
    /// requested with `stopOnEntry`.
    stop_on_entry: bool,
    /// The step a `next`/`stepIn`/`stepOut`/`ironplc/stepScan` request asked
    /// for.
    step: Option<StepMode>,
    /// Stops before the first instruction, because a step ran its cycle out:
    /// the step lands at the start of the new scan rather than at the
    /// frame-less boundary between the two.
    land_scan_step: bool,
}

impl NextRound {
    /// The hook that makes a round of `running` do this.
    ///
    /// It is built fresh for each round because it borrows the breakpoints,
    /// which a `setBreakpoints` request changes between rounds.
    fn hook<'a>(
        self,
        breakpoints: &'a SourceBreakpoints,
        debug: Option<&'a DebugSection>,
        running: &VmRunning,
    ) -> DebuggerHook<'a> {
        let mut hook = DebuggerHook::new(breakpoints.table());
        if let Some(debug) = debug {
            hook.step_by_line(debug);
        }
        if self.suppress_breakpoint {
            hook.suppress_next_breakpoint();
        }
        if self.stop_on_entry {
            hook.stop_on_entry();
        }
        if self.land_scan_step {
            hook.land_scan_step();
        }
        if let Some(mode) = self.step {
            // Seed the hook to the paused position so the step's origin
            // is where the VM actually stopped, not scan entry. Frames
            // are outermost-first; the entry frame is depth 0.
            let frames = running.debug_frames();
            if let Some(frame) = frames.last() {
                hook.seed_resume_position(frames.len() - 1, frame.function_id, frame.pc);
            }
            match mode {
                StepMode::Over => hook.step_over(),
                StepMode::In => hook.step_in(),
                StepMode::Out => hook.step_out(),
                StepMode::Scan => hook.step_scan(),
                StepMode::None => {}
            }
        }
        hook
    }
}

/// The name of the one DAP thread: the name the container records for the
/// task the debuggee's program instance runs under (the launch preconditions
/// allow exactly one instance), or [`UNNAMED_THREAD`] when it records none.
pub(super) fn thread_name(container: &Container) -> String {
    container
        .task_table
        .programs
        .first()
        .and_then(|program| container.task_name(program.task_id))
        .unwrap_or(UNNAMED_THREAD)
        .to_string()
}

/// The cycle time to assume for a freewheeling program.
///
/// An out-of-range `freewheelingIntervalMs` falls back to the default rather
/// than failing the launch — a debug session that will not start is a poor
/// answer to a typo in a launch configuration — and the notice reports the
/// value actually used either way.
fn assumed_freewheeling_interval(interval_ms: Option<f64>) -> Duration {
    interval_ms
        .and_then(|ms| interval_from_ms(ms).ok())
        .unwrap_or(DEFAULT_FREEWHEELING_INTERVAL)
}

/// The console line telling the user which cycle time the session assumed.
///
/// Every timer in a freewheeling program elapses on this assumption, so a
/// session that did not state it would leave the user unable to explain what
/// they are watching. It points at the launch configuration rather than at a
/// named setting, which would go stale the moment the setting is renamed.
fn freewheeling_notice(interval: Duration) -> String {
    format!(
        "This program declares no INTERVAL, so it has no scan cycle time of its own. \
         Assuming {} ms per scan; change it in the launch configuration.\n",
        interval.as_secs_f64() * 1_000.0
    )
}

/// The body of an `output` event carrying one line to the debug console.
/// `category` is `console` for a notice from the debugger and `stderr` for an
/// error.
fn output_body(category: &str, text: &str) -> Option<Value> {
    Some(json!({ "category": category, "output": text }))
}

/// The body of a `stopped` event for `reason`, scoped to the single thread.
fn stopped_body(reason: &'static str) -> StoppedEventBody {
    StoppedEventBody {
        reason,
        thread_id: Some(THREAD_ID),
        description: None,
        text: None,
        all_threads_stopped: true,
    }
}

/// The body of the `stopped` event for a trap whose [`trap_message`] is
/// `message`.
fn trap_stopped_body(message: String) -> StoppedEventBody {
    StoppedEventBody {
        description: Some("Paused on runtime error".to_string()),
        text: Some(message),
        ..stopped_body("exception")
    }
}

/// The message for a trap, worded as `ironplcvm run` reports the same trap.
fn trap_message(container: &Container, fault: &FaultContext) -> String {
    let location = FaultLocation::new(container, fault.task_id, fault.instance_id);
    format!(
        "{} - runtime error: {} ({location})",
        fault.trap.v_code(),
        fault.trap
    )
}

/// Applies a `setBreakpoints` request: replaces the breakpoints of the source
/// it names and returns the response body echoing each requested breakpoint's
/// resolved state.
///
/// DAP `setBreakpoints` carries the full set for one source, so breakpoints
/// set for other sources stay armed. Line→location resolution is delegated to
/// [`debug_info`], which snaps each breakpoint forward to the nearest
/// executable line; the response echoes the *bound* line so the editor moves
/// the marker to where the breakpoint actually took effect.
fn set_breakpoints(
    request: &Request,
    debug: Option<&DebugSection>,
    breakpoints: &mut SourceBreakpoints,
) -> Option<Value> {
    let args: SetBreakpointsArguments = request
        .arguments
        .as_ref()
        .and_then(|v| serde_json::from_value(v.clone()).ok())?;

    let source_path = args.source.path.clone().unwrap_or_default();
    let source = Some(args.source.clone());

    let mut locations = Vec::new();
    let resolved: Vec<Breakpoint> = args
        .breakpoints
        .iter()
        .map(|bp| {
            // `bp.line` is already narrowed to the container's `SourceLine` by
            // the serde layer; `None` means the client sent a line the debug
            // section cannot represent, which resolves to nothing.
            let resolved = bp
                .line
                .and_then(|line| debug_info::resolve_breakpoint(debug, &source_path, line));
            match resolved {
                Some(resolved) => {
                    locations.extend(resolved.locations);
                    Breakpoint {
                        verified: true,
                        line: Some(resolved.line),
                        source: source.clone(),
                        message: None,
                    }
                }
                None => Breakpoint {
                    verified: false,
                    line: bp.line,
                    source: source.clone(),
                    message: Some("no executable location for this line".to_string()),
                },
            }
        })
        .collect();
    breakpoints.replace(&source_path, &locations);

    serde_json::to_value(SetBreakpointsResponseBody {
        breakpoints: resolved,
    })
    .ok()
}

/// Builds the `stackTrace` response body from the stopped instance's live
/// frames. DAP orders frames innermost-first; [`VmRunning::debug_frames`] is
/// outermost-first, so the walk is reversed. Each frame is resolved by
/// [`debug_info`] to its POU name and source location (FUNC_NAME + line map).
fn stack_trace_body(running: &VmRunning, debug: Option<&DebugSection>) -> Option<Value> {
    let frames = running.debug_frames();
    let stack_frames: Vec<StackFrame> = frames
        .iter()
        .enumerate()
        .rev()
        .map(|(index, frame)| {
            let info = debug_info::resolve_frame(debug, frame.function_id, frame.pc);
            StackFrame {
                id: index as i64,
                name: info.name,
                line: info.line,
                column: info.column,
                source: info.source.map(|(name, path)| Source {
                    name: Some(name),
                    path: Some(path),
                }),
            }
        })
        .collect();
    let total = stack_frames.len() as i64;
    serde_json::to_value(StackTraceResponseBody {
        stack_frames,
        total_frames: Some(total),
    })
    .ok()
}

/// Builds the `scopes` response body for the frame the request names, whose
/// id is its index in [`VmRunning::debug_frames`] (see [`stack_trace_body`]).
/// A request that names no frame gets the innermost one's.
fn scopes_body(scopes: &Scopes, running: &VmRunning, request: &Request) -> Option<Value> {
    let frame = match arguments::<ScopesArguments>(request) {
        Some(args) => usize::try_from(args.frame_id).unwrap_or(usize::MAX),
        None => running.debug_frames().len().saturating_sub(1),
    };
    serde_json::to_value(ScopesResponseBody {
        scopes: scopes.of_frame(running, frame),
    })
    .ok()
}

/// Builds the `variables` response body for the scope the request names.
fn variables_body(scopes: &Scopes, running: &VmRunning, request: &Request) -> Option<Value> {
    let variables = arguments::<VariablesArguments>(request)
        .map(|args| scopes.variables(running, args.variables_reference))
        .unwrap_or_default();
    serde_json::to_value(VariablesResponseBody { variables }).ok()
}

/// The arguments of `request`, or `None` when it has none of the shape `T`.
fn arguments<T: DeserializeOwned>(request: &Request) -> Option<T> {
    serde_json::from_value(request.arguments.clone()?).ok()
}
