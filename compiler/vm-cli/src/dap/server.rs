//! The single-threaded DAP event loop.
//!
//! This module drives the `initialize` → `launch` → `setBreakpoints` →
//! `configurationDone` → (run) → `stopped` → inspect → `continue` →
//! `terminated` → `disconnect` lifecycle against the VM debug engine. Every
//! request is gated through the [`state::legal`] table; an illegal or
//! not-yet-supported request is answered with a DAP error whose message is
//! `requestNotApplicable`. The single-threaded design is described in
//! `specs/design/debugger-support.md` §"Single-threaded DAP loop (v1)".
//!
//! The loop is split at the launch boundary so lifetimes stay simple: the
//! *pre-launch* loop ([`serve`]) handles `initialize` / `disconnect` and the
//! `launch` preconditions with nothing borrowed; once preconditions pass it
//! hands the owned [`Container`] to [`launched_session`], which sizes the VM
//! buffers, starts the VM, and runs the *post-launch* run/stop loop borrowing
//! them.

use std::io::{self, BufRead, Write};
use std::num::NonZeroU64;
use std::path::Path;
use std::time::Duration;

use ironplc_container::debug_section::DebugSection;
use ironplc_container::{Container, VarIndex};
use ironplc_vm::{
    has_freewheeling_task, interval_from_ms, interval_us, resolve_cycle_time, DebuggerHook,
    FaultContext, FaultLocation, PauseReason, RoundOutcome, StepMode, VmBuffers, VmRunning,
    DEFAULT_FREEWHEELING_INTERVAL,
};
use serde::Serialize;
use serde_json::{json, Value};

use super::breakpoints::SourceBreakpoints;
use super::debug_info;
use super::framing;
use super::launch;
use super::state::{self, Command, Phase};
use super::types::{
    Breakpoint, Capabilities, ContinueResponseBody, Event, LaunchRequestArguments, Request,
    Response, Scope, ScopesResponseBody, SetBreakpointsArguments, SetBreakpointsResponseBody,
    Source, StackFrame, StackTraceResponseBody, StoppedEventBody, Thread, ThreadsResponseBody,
    Variable, VariablesArguments, VariablesResponseBody,
};

/// The id of the single synthetic thread the v1 server exposes.
const THREAD_ID: i64 = 1;

/// The thread's name when the container records no name for the debuggee's
/// task: an older container, or the implicit task of a program declared
/// without a `CONFIGURATION`.
const UNNAMED_THREAD: &str = "plc";

/// The `variablesReference` handle for the `Program` scope: the program's ST
/// variables. Non-zero so DAP treats it as expandable; the (flat) list of
/// program variables is returned for it. Structured expansion (nested FB fields)
/// is a later phase, so every returned
/// [`Variable`](super::types::Variable) has `variablesReference: 0`.
const PROGRAM_REF: i64 = 1;

/// The `variablesReference` handle for the `Runtime` scope: VM-level state that
/// is not a program variable. Keeping it in its own scope means a synthetic
/// entry can never collide with an ST variable of the same name.
const RUNTIME_REF: i64 = 2;

/// The DAP `message` returned for any request that is illegal in the current
/// phase or not supported by this server slice.
const REQUEST_NOT_APPLICABLE: &str = "requestNotApplicable";

/// Serializes a DAP message and writes it with Content-Length framing.
fn send<W: Write, T: Serialize>(writer: &mut W, message: &T) -> io::Result<()> {
    let body =
        serde_json::to_vec(message).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    framing::write_message(writer, &body)
}

/// Returns the current outgoing sequence number and advances the counter.
fn take_seq(seq: &mut i64) -> i64 {
    let current = *seq;
    *seq += 1;
    current
}

/// Runs the DAP server over `reader`/`writer` until the client disconnects or
/// the stream ends.
///
/// This is the pre-launch loop: it services `initialize` and `disconnect`,
/// evaluates the `launch` preconditions, and — on a satisfied `launch` — hands
/// off to [`launched_session`] and returns whatever that returns. A launch that
/// fails a precondition is answered with an error and the loop continues, so
/// the client may retry or disconnect.
pub fn serve<R: BufRead, W: Write>(reader: &mut R, writer: &mut W) -> io::Result<()> {
    let mut seq: i64 = 1;
    let mut phase = Phase::Initialized;

    loop {
        let Some(body) = framing::read_message(reader)? else {
            // Clean end-of-stream between messages: the client went away.
            return Ok(());
        };
        let Ok(request) = serde_json::from_slice::<Request>(&body) else {
            // A frame we cannot parse as a request carries no seq to answer;
            // skip it rather than crash the session.
            continue;
        };

        let command = Command::from_request(&request.command);
        let legal_here = command.is_some_and(|c| state::legal(phase, c));

        match command {
            Some(Command::Initialize) if legal_here => {
                let caps = Capabilities {
                    supports_configuration_done_request: true,
                };
                let body = serde_json::to_value(caps).ok();
                send(
                    writer,
                    &Response::success(take_seq(&mut seq), &request, body),
                )?;
                // DAP: the `initialized` event follows the initialize response.
                send(writer, &Event::new(take_seq(&mut seq), "initialized", None))?;
                phase = Phase::Configuring;
            }
            Some(Command::Launch) if legal_here => {
                match load_and_check(&request) {
                    Ok((container, args, scan_limit)) => {
                        // Preconditions hold: own the container and run the
                        // rest of the session against a live VM.
                        return launched_session(
                            reader, writer, &mut seq, container, args, scan_limit, &request,
                        );
                    }
                    Err(message) => {
                        send(
                            writer,
                            &Response::error(take_seq(&mut seq), &request, message),
                        )?;
                    }
                }
            }
            Some(Command::Disconnect) => {
                send(
                    writer,
                    &Response::success(take_seq(&mut seq), &request, None),
                )?;
                return Ok(());
            }
            _ => {
                // Illegal in this phase, an unknown command, or a request this
                // slice does not yet implement.
                send(
                    writer,
                    &Response::error(take_seq(&mut seq), &request, REQUEST_NOT_APPLICABLE),
                )?;
            }
        }
    }
}

/// The name of the one DAP thread: the name the container records for the
/// task the debuggee's program instance runs under (the launch preconditions
/// allow exactly one instance), or [`UNNAMED_THREAD`] when it records none.
fn thread_name(container: &Container) -> String {
    container
        .task_table
        .programs
        .first()
        .and_then(|program| container.task_name(program.task_id))
        .unwrap_or(UNNAMED_THREAD)
        .to_string()
}

/// Parses the `launch` arguments, loads the container, and checks the launch
/// preconditions. Returns the loaded container, the parsed arguments, and the
/// validated scan bound on success, or the DAP error message to report on
/// failure.
///
/// The scan bound is validated here rather than in the session so an
/// unsatisfiable `scanLimit` fails the `launch` request itself, before the VM
/// starts and before any event is sent.
fn load_and_check(
    request: &Request,
) -> Result<(Container, LaunchRequestArguments, Option<NonZeroU64>), String> {
    // A value no argument's type can hold (a fractional `scanLimit`, say)
    // fails the whole parse and lands here too. The VS Code schema types
    // `scanLimit` as an integer, so the editor flags that before launch.
    let args: LaunchRequestArguments = request
        .arguments
        .as_ref()
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .ok_or_else(|| launch::LaunchError::ProgramArgMissing.to_string())?;

    let scan_limit = launch::check_scan_limit(args.scan_limit).map_err(|e| e.to_string())?;
    let container = launch::load_container(Path::new(&args.program)).map_err(|e| e.to_string())?;
    launch::check_preconditions(&container).map_err(|e| e.to_string())?;
    Ok((container, args, scan_limit))
}

/// Owns the loaded `container`, starts the VM, answers the `launch` request,
/// and runs the post-launch run/stop loop.
///
/// The `container` and the buffers sized from it live here so the [`VmRunning`]
/// can borrow them for the remainder of the session.
///
/// The loop alternates between two modes (see
/// `specs/design/debugger-support.md` §"Single-threaded DAP loop (v1)"): when
/// `Running`, it drives one `run_round_debug` and reacts to the outcome;
/// otherwise it reads and services one client request. Because the
/// [`SourceBreakpoints`] are mutated between rounds (a `setBreakpoints` at a
/// pause) while the [`DebuggerHook`] borrows it during a round, the hook is
/// built fresh per round; after a breakpoint pause the next hook is told to
/// suppress that location once so `continue` makes forward progress.
///
/// The loop keeps scanning: on `RoundOutcome::Completed` it runs the next scan
/// (so breakpoints re-fire every cycle and variables evolve across cycles)
/// rather than terminating after one scan. `scan_limit` bounds a runaway
/// program — the session terminates once `scan_count` reaches it, and `None`
/// (the client sent no `scanLimit`) means no bound — and `stopOnEntry` pauses
/// before the first instruction of the first scan.
///
/// Execution control is `continue`, single-stepping (`next`/`stepIn`/
/// `stepOut`), and scan stepping (`ironplc/stepScan`); a step is armed on the
/// next round's hook, seeded from the paused frames so it measures from the
/// real pause point. A scan step, and any other step that reaches the end of
/// the scan, spans two rounds: the first runs the cycle out to
/// `RoundOutcome::PausedAfterScan`, the second stops at the first instruction
/// of the new scan so the stop has a frame to show.
///
/// A trap stops the session in `Faulted`: the client can inspect the program
/// where it failed, but not resume it, and only `disconnect` ends the session.
///
/// Current limitation: a free-running program with no breakpoint and no
/// `scanLimit` scans until the client disconnects — the single-threaded loop
/// cannot service an interactive `pause` (a Phase 6 cut).
fn launched_session<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    seq: &mut i64,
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

    let mut bufs = VmBuffers::from_container(&container);
    let thread_name = thread_name(&container);

    // Construct + start the VM. Buffer sizing (operand stack, variable table,
    // data region, and the frame stack from `header.max_call_depth`) is done by
    // `VmBuffers::from_container`, reused from the `ironplcvm` embedding path.
    let mut running = match launch::start_vm(&container, &mut bufs) {
        Ok(running) => running,
        Err(err) => {
            send(
                writer,
                &Response::error(take_seq(seq), launch_request, err.to_string()),
            )?;
            return Ok(());
        }
    };

    // Preconditions, buffer sizing, and start all succeeded.
    send(
        writer,
        &Response::success(take_seq(seq), launch_request, None),
    )?;

    let debug = container.debug_section.as_ref();
    let mut breakpoints = SourceBreakpoints::default();
    // The session opens in `Configuring`: the client sets breakpoints and then
    // sends `configurationDone` to begin the run.
    let mut phase = Phase::Configuring;
    // The step the clock takes per completed scan, in the whole microseconds
    // the VM counts.
    let scan_step = Duration::from_micros(interval_us(scan_advance));
    let mut uptime = Duration::ZERO;
    if freewheeling {
        // Report the rate actually used, not the one requested: an out-of-range
        // or vanishingly small request lands on the fallback above.
        send(
            writer,
            &output(take_seq(seq), "console", &freewheeling_notice(scan_advance)),
        )?;
    }
    // Set after a breakpoint pause so the next resume skips that one location
    // instead of re-triggering in place.
    let mut suppress_bp = false;
    // Armed once, before the first scan, when the launch requested `stopOnEntry`.
    let mut pending_stop_on_entry = args.stop_on_entry;
    // Set by a `next`/`stepIn`/`stepOut`/`ironplc/stepScan` request; armed on
    // the next round's hook.
    let mut pending_step: Option<StepMode> = None;
    // Set when a step ran its cycle out: the next round stops before its
    // first instruction, so the step lands at the start of the new scan
    // rather than at the frame-less boundary between the two.
    let mut pending_scan_landing = false;

    loop {
        if phase == Phase::Running {
            let outcome = {
                let mut hook = DebuggerHook::new(breakpoints.table());
                if let Some(debug) = debug {
                    hook.step_by_line(debug);
                }
                if suppress_bp {
                    hook.suppress_next_breakpoint();
                    suppress_bp = false;
                }
                if pending_stop_on_entry {
                    hook.stop_on_entry();
                    pending_stop_on_entry = false;
                }
                if pending_scan_landing {
                    hook.land_scan_step();
                    pending_scan_landing = false;
                }
                if let Some(mode) = pending_step.take() {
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
                running.run_round_debug(uptime, &mut hook)
            };
            // Program time moves one cycle per *completed* scan. A round that
            // paused mid-scan ran no cycle, so advancing there would make a
            // timer depend on how the user stepped — the clock would jump a
            // cycle for every breakpoint hit, and the scan after a pause would
            // start late. `PausedAfterScan` did finish its cycle and stops at
            // the boundary, so it counts.
            if matches!(
                outcome,
                Ok(RoundOutcome::Completed | RoundOutcome::PausedAfterScan)
            ) {
                uptime = uptime.saturating_add(scan_step);
            }

            match outcome {
                // A completed scan keeps the debugger scanning: run the next
                // cycle unless a `scanLimit` bound has been reached.
                Ok(RoundOutcome::Completed) => {
                    if scan_limit_reached(scan_limit, &running) {
                        send(writer, &Event::new(take_seq(seq), "terminated", None))?;
                        phase = Phase::Terminated;
                    }
                    // Otherwise stay in `Running`: the loop drives the next scan.
                }
                // A step ran its cycle out: a scan step, or one off the scan's
                // last line. The boundary itself has no frames to inspect, so
                // run one more round with the landing armed and stop at the
                // first instruction of the new scan -- unless the finished
                // cycle reached the `scanLimit`, in which case there is no
                // next scan to land in.
                Ok(RoundOutcome::PausedAfterScan) => {
                    if scan_limit_reached(scan_limit, &running) {
                        send(writer, &Event::new(take_seq(seq), "terminated", None))?;
                        phase = Phase::Terminated;
                    } else {
                        pending_scan_landing = true;
                    }
                }
                Ok(RoundOutcome::Paused(reason)) => {
                    let dap_reason = match reason {
                        PauseReason::Breakpoint(_) => {
                            // Skip this location on the following resume.
                            suppress_bp = true;
                            "breakpoint"
                        }
                        // A step landing, whether mid-scan or in the landing
                        // round of a step that ran its cycle out.
                        PauseReason::Step => {
                            suppress_bp = true;
                            "step"
                        }
                        PauseReason::Entry => "entry",
                    };
                    send(writer, &stopped_event(take_seq(seq), dap_reason))?;
                    phase = Phase::Paused;
                }
                Err(fault) => {
                    // The stop shows the message only while the client stays on
                    // it; the console keeps it, and reaches a client that does
                    // not render the stop's text.
                    let message = trap_message(&container, &fault);
                    send(
                        writer,
                        &output(take_seq(seq), "stderr", &format!("{message}\n")),
                    )?;
                    send(writer, &trap_stopped_event(take_seq(seq), message))?;
                    phase = Phase::Faulted;
                }
            }
            continue;
        }

        // Stopped mode: read and service one request.
        let Some(body) = framing::read_message(reader)? else {
            return Ok(());
        };
        let Ok(request) = serde_json::from_slice::<Request>(&body) else {
            continue;
        };

        let command = Command::from_request(&request.command);
        let legal_here = command.is_some_and(|c| state::legal(phase, c));

        match command {
            Some(Command::Disconnect) => {
                send(writer, &Response::success(take_seq(seq), &request, None))?;
                return Ok(());
            }
            Some(Command::ConfigurationDone) if legal_here => {
                send(writer, &Response::success(take_seq(seq), &request, None))?;
                phase = Phase::Running;
            }
            Some(Command::SetBreakpoints) if legal_here => {
                let body = set_breakpoints(&request, debug, &mut breakpoints);
                send(writer, &Response::success(take_seq(seq), &request, body))?;
            }
            Some(Command::Threads) if legal_here => {
                let body = serde_json::to_value(ThreadsResponseBody {
                    threads: vec![Thread {
                        id: THREAD_ID,
                        name: thread_name.clone(),
                    }],
                })
                .ok();
                send(writer, &Response::success(take_seq(seq), &request, body))?;
            }
            Some(Command::StackTrace) if legal_here => {
                let body = stack_trace_body(&running, debug);
                send(writer, &Response::success(take_seq(seq), &request, body))?;
            }
            Some(Command::Scopes) if legal_here => {
                // Two scopes: the program's own variables, and VM-level runtime
                // state. The client re-requests both at every stop, so the
                // runtime values track execution without any polling.
                let body = serde_json::to_value(ScopesResponseBody {
                    scopes: vec![
                        Scope {
                            // Not "Variables": DAP clients render scopes inside
                            // a pane already titled Variables, so that name
                            // reads as Variables > Variables. The scope names
                            // what kind of state it holds -- the program's, as
                            // against the VM's.
                            name: "Program".to_string(),
                            variables_reference: PROGRAM_REF,
                            expensive: false,
                        },
                        Scope {
                            name: "Runtime".to_string(),
                            variables_reference: RUNTIME_REF,
                            expensive: false,
                        },
                    ],
                })
                .ok();
                send(writer, &Response::success(take_seq(seq), &request, body))?;
            }
            Some(Command::Variables) if legal_here => {
                // Dispatch on the handle the client asked for. Before the
                // `Runtime` scope existed this argument was ignored and the
                // program variables were returned for *any* reference; a
                // reference we never handed out now yields an empty list
                // rather than a plausible-looking wrong answer.
                let reference = request
                    .arguments
                    .as_ref()
                    .and_then(|v| serde_json::from_value::<VariablesArguments>(v.clone()).ok())
                    .map_or(PROGRAM_REF, |a| a.variables_reference);
                let body = match reference {
                    PROGRAM_REF => program_variables_body(&running, debug),
                    RUNTIME_REF => runtime_variables_body(&running),
                    _ => serde_json::to_value(VariablesResponseBody { variables: vec![] }).ok(),
                };
                send(writer, &Response::success(take_seq(seq), &request, body))?;
            }
            Some(Command::Continue) if legal_here => {
                let body = serde_json::to_value(ContinueResponseBody {
                    all_threads_continued: true,
                })
                .ok();
                send(writer, &Response::success(take_seq(seq), &request, body))?;
                phase = Phase::Running;
            }
            Some(Command::Next) if legal_here => {
                send(writer, &Response::success(take_seq(seq), &request, None))?;
                pending_step = Some(StepMode::Over);
                phase = Phase::Running;
            }
            Some(Command::StepIn) if legal_here => {
                send(writer, &Response::success(take_seq(seq), &request, None))?;
                pending_step = Some(StepMode::In);
                phase = Phase::Running;
            }
            Some(Command::StepOut) if legal_here => {
                send(writer, &Response::success(take_seq(seq), &request, None))?;
                pending_step = Some(StepMode::Out);
                phase = Phase::Running;
            }
            Some(Command::StepScan) if legal_here => {
                send(writer, &Response::success(take_seq(seq), &request, None))?;
                pending_step = Some(StepMode::Scan);
                phase = Phase::Running;
            }
            _ => {
                // Illegal in this phase or an unknown command.
                send(
                    writer,
                    &Response::error(take_seq(seq), &request, REQUEST_NOT_APPLICABLE),
                )?;
            }
        }
    }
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

/// A DAP `output` event carrying one line to the debug console. `category` is
/// `console` for a notice from the debugger and `stderr` for an error.
fn output(seq: i64, category: &str, text: &str) -> Event {
    Event::new(
        seq,
        "output",
        Some(json!({ "category": category, "output": text })),
    )
}

/// Whether the launch's `scanLimit` bound (if any) has been reached, so the
/// session should terminate rather than start another cycle.
fn scan_limit_reached(scan_limit: Option<NonZeroU64>, running: &VmRunning) -> bool {
    scan_limit.is_some_and(|limit| running.scan_count() >= limit.get())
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

/// Builds the `stopped` event for `reason`.
fn stopped_event(seq: i64, reason: &'static str) -> Event {
    Event::new(
        seq,
        "stopped",
        serde_json::to_value(stopped_body(reason)).ok(),
    )
}

/// Builds the `stopped` event for a trap whose [`trap_message`] is `message`.
fn trap_stopped_event(seq: i64, message: String) -> Event {
    let body = StoppedEventBody {
        description: Some("Paused on runtime error".to_string()),
        text: Some(message),
        ..stopped_body("exception")
    };
    Event::new(seq, "stopped", serde_json::to_value(body).ok())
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

/// Builds the `Program` scope's contents: every program variable slot, rendered
/// by [`debug_info`] with its VAR_NAME name/type and a value formatted per its
/// IEC type tag (STRING values are read from the data region).
///
/// The list is unfiltered — locals and globals together — which is why the scope
/// is named `Program` rather than `Locals`. Splitting it by `var_section` into
/// Locals / Inputs / Outputs / In-Out / Globals is the design's end state; the
/// data for it is already in `VarNameEntry::var_section`.
fn program_variables_body(running: &VmRunning, debug: Option<&DebugSection>) -> Option<Value> {
    let count = running.num_variables();
    let values: Vec<u64> = (0..count)
        .map(|i| running.read_variable_raw(VarIndex::new(i)).unwrap_or(0))
        .collect();
    let variables = debug_info::render_variables(debug, &values, running.data_region());
    serde_json::to_value(VariablesResponseBody { variables }).ok()
}

/// Builds the `Runtime` scope's contents: VM-level state that is not a program
/// variable — the completed-scan-cycle count and the VM's monotonic uptime,
/// which the client re-reads at every stop, so they are simply on screen rather
/// than behind a "show me" button. Cycle timing and next-due can join this list
/// without adding another scope.
fn runtime_variables_body(running: &VmRunning) -> Option<Value> {
    let variables = vec![
        Variable {
            name: "scanCount".to_string(),
            value: running.scan_count().to_string(),
            // The VM counter is a u64; ULINT is its IEC 61131-3 spelling.
            type_name: Some("ULINT".to_string()),
            variables_reference: 0,
        },
        Variable {
            name: "systemUptime".to_string(),
            // How long the VM has run as of the current scan cycle, rendered in
            // milliseconds. The VM tracks it whether or not the program
            // declares the uptime globals, so this shows time even for a
            // program compiled without `--allow-system-uptime-global`.
            value: (running.uptime().as_millis() as i64).to_string(),
            // The same i64 milliseconds `__SYSTEM_UP_LTIME` holds; LINT is its
            // IEC 61131-3 spelling.
            type_name: Some("LINT".to_string()),
            variables_reference: 0,
        },
    ];
    serde_json::to_value(VariablesResponseBody { variables }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_container::debug_section::{
        iec_type_tag, var_section, VarNameEntry, SOURCE_FILE_HASH_LEN,
    };
    use ironplc_container::{
        opcode, ContainerBuilder, FuncNameEntry, FunctionId, InstanceId, LineMapEntry,
        ProgramInstanceEntry, SourceColumn, SourceFileEntry, SourceFileId, SourceLine, TaskEntry,
        TaskId, TaskNameEntry, TaskType, VarIndex,
    };
    use serde_json::{json, Value};
    use std::io::Cursor;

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

    /// The source file every fixture container claims to be compiled from.
    fn demo_source_file() -> SourceFileEntry {
        SourceFileEntry {
            path: "demo.st".into(),
            content_hash: [0u8; SOURCE_FILE_HASH_LEN],
        }
    }

    /// A line-map entry for `demo.st` mapping `offset` in `function_id` to
    /// `line` (column 1).
    fn line_entry(function_id: FunctionId, offset: u16, line: u16) -> LineMapEntry {
        LineMapEntry {
            function_id,
            bytecode_offset: offset,
            file_id: SourceFileId::new(0),
            source_line: SourceLine::new(line),
            source_column: SourceColumn::new(1),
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

    /// Writes a single-instance container with a debug section to a temp file
    /// and returns the file (kept alive by the caller) plus its path string.
    fn single_instance_debug_container_file() -> (tempfile::NamedTempFile, String) {
        let container = ContainerBuilder::new()
            .num_variables(1)
            .add_function(FunctionId::new(0), &[0x8C], 0, 1, 0)
            .max_call_depth(1)
            .add_var_name(a_var_name())
            .build();
        write_container_to_temp(&container)
    }

    fn no_debug_container_file() -> (tempfile::NamedTempFile, String) {
        let container = ContainerBuilder::new()
            .num_variables(1)
            .add_function(FunctionId::new(0), &[0x8C], 0, 1, 0)
            .max_call_depth(1)
            .build();
        write_container_to_temp(&container)
    }

    fn multi_instance_container_file() -> (tempfile::NamedTempFile, String) {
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
        write_container_to_temp(&container)
    }

    /// Passes the launch preconditions (debug section, single instance) but the
    /// init function divides by zero, so `start()` traps.
    fn init_traps_container_file() -> (tempfile::NamedTempFile, String) {
        #[rustfmt::skip]
        let bytecode: Vec<u8> = vec![
            0x00, 0x00, 0x00, // LOAD_CONST_I32 pool[0] (10)
            0x00, 0x01, 0x00, // LOAD_CONST_I32 pool[1] (0)
            0x30,             // DIV_I32 -> DivideByZero
            0x8C,             // RET_VOID
        ];
        let container = ContainerBuilder::new()
            .num_variables(1)
            .add_i32_constant(10)
            .add_i32_constant(0)
            .add_function(FunctionId::new(0), &bytecode, 2, 1, 0)
            .max_call_depth(1)
            .add_var_name(a_var_name())
            .build();
        write_container_to_temp(&container)
    }

    fn write_container_to_temp(
        container: &ironplc_container::Container,
    ) -> (tempfile::NamedTempFile, String) {
        use std::io::Write as _;
        let mut buf = Vec::new();
        container.write_to(&mut buf).unwrap();
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(&buf).unwrap();
        file.flush().unwrap();
        let path = file.path().to_string_lossy().into_owned();
        (file, path)
    }

    fn frame(request: &Value) -> Vec<u8> {
        let mut buf = Vec::new();
        let body = serde_json::to_vec(request).unwrap();
        framing::write_message(&mut buf, &body).unwrap();
        buf
    }

    /// Feeds `requests` (each already a DAP request value) through `serve` and
    /// returns the framed responses/events it wrote, decoded as JSON.
    fn run_server(requests: &[Value]) -> Vec<Value> {
        let mut input = Vec::new();
        for req in requests {
            input.extend_from_slice(&frame(req));
        }
        let mut reader = Cursor::new(input);
        let mut writer: Vec<u8> = Vec::new();
        serve(&mut reader, &mut writer).unwrap();

        let mut out_reader = Cursor::new(writer);
        let mut messages = Vec::new();
        while let Some(body) = framing::read_message(&mut out_reader).unwrap() {
            messages.push(serde_json::from_slice(&body).unwrap());
        }
        messages
    }

    #[test]
    fn serve_when_initialize_then_returns_capabilities_and_initialized_event() {
        let out = run_server(&[json!({"seq": 1, "type": "request", "command": "initialize"})]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["type"], "response");
        assert_eq!(out[0]["command"], "initialize");
        assert_eq!(out[0]["success"], true);
        assert_eq!(out[0]["body"]["supportsConfigurationDoneRequest"], true);
        // Only the one capability is advertised in this phase.
        assert_eq!(out[0]["body"].as_object().unwrap().len(), 1);
        assert_eq!(out[1]["type"], "event");
        assert_eq!(out[1]["event"], "initialized");
    }

    #[test]
    fn serve_when_initialize_launch_disconnect_then_full_handshake_succeeds() {
        let (_file, path) = single_instance_debug_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "disconnect"}),
        ]);
        // initialize response, initialized event, launch response, the
        // assumed-cycle-time notice (this container's task is freewheeling),
        // disconnect response.
        assert_eq!(out.len(), 5);
        let launch = responses(&out, "launch")[0];
        assert_eq!(launch["success"], true);
        assert_eq!(launch["request_seq"], 2);
        let disconnect = responses(&out, "disconnect")[0];
        assert_eq!(disconnect["success"], true);
    }

    #[test]
    fn serve_when_launch_before_initialize_then_request_not_applicable() {
        let (_file, path) = single_instance_debug_container_file();
        let out = run_server(&[json!({"seq": 1, "type": "request", "command": "launch",
                                      "arguments": {"program": path}})]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["success"], false);
        assert_eq!(out[0]["message"], "requestNotApplicable");
    }

    #[test]
    fn serve_when_launch_container_without_debug_then_no_debug_info_error() {
        let (_file, path) = no_debug_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
        ]);
        let launch = out.last().unwrap();
        assert_eq!(launch["command"], "launch");
        assert_eq!(launch["success"], false);
        // The message is V-coded (V6009) rather than a bare string.
        assert!(launch["message"].as_str().unwrap().starts_with("V6009 - "));
    }

    #[test]
    fn serve_when_launch_multi_instance_then_multi_instance_error() {
        let (_file, path) = multi_instance_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
        ]);
        let launch = out.last().unwrap();
        assert_eq!(launch["success"], false);
        let message = launch["message"].as_str().unwrap();
        assert!(message.starts_with("V6010 - "));
        assert!(message.contains("MultiInstanceUnsupported"));
    }

    #[test]
    fn serve_when_launch_vm_fails_to_start_then_launch_error() {
        // Preconditions pass, but the init function traps → launch fails.
        let (_file, path) = init_traps_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
        ]);
        let launch = out.last().unwrap();
        assert_eq!(launch["command"], "launch");
        assert_eq!(launch["success"], false);
        let message = launch["message"].as_str().unwrap();
        // The start-time trap surfaces its own V-code (divide by zero → V4001).
        assert!(message.starts_with("V4001 - "));
        assert!(message.contains("launch failed to start"));
    }

    #[test]
    fn serve_when_launch_precondition_fails_then_session_continues_to_disconnect() {
        // A failed precondition leaves the pre-launch loop live: a subsequent
        // disconnect is still serviced.
        let (_file, path) = no_debug_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "disconnect"}),
        ]);
        let disconnect = out.last().unwrap();
        assert_eq!(disconnect["command"], "disconnect");
        assert_eq!(disconnect["success"], true);
    }

    #[test]
    fn serve_when_launch_missing_program_arg_then_error() {
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch", "arguments": {}}),
        ]);
        let launch = out.last().unwrap();
        assert_eq!(launch["success"], false);
        let message = launch["message"].as_str().unwrap();
        assert!(message.starts_with("V6008 - "));
        assert!(message.contains("'program'"));
    }

    #[test]
    fn serve_when_launch_scan_limit_zero_then_error_instead_of_one_scan_session() {
        // Zero used to bound the run at the first completed scan -- the most
        // restrictive setting reachable, and the one the docs called unlimited
        // (#1515). It is now rejected before the VM starts, so no session runs.
        let (_file, path) = single_instance_debug_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 0}}),
        ]);
        let launch = out.last().unwrap();
        assert_eq!(launch["command"], "launch");
        assert_eq!(launch["success"], false);
        let message = launch["message"].as_str().unwrap();
        // The same code as a missing `program`: one code for a bad argument,
        // with the message naming which one.
        assert!(message.starts_with("V6008 - "));
        assert!(message.contains("'scanLimit'"));
        assert!(message.contains("omit it"));
        // The launch never reached the VM, so there is no terminated event.
        assert!(events(&out, "terminated").is_empty());
    }

    #[test]
    fn serve_when_launch_scan_limit_negative_then_scan_limit_error_not_missing_program() {
        // `-1` is signed-parsed precisely so the response names the argument
        // that is actually wrong rather than `program`.
        let (_file, path) = single_instance_debug_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": -1}}),
        ]);
        let launch = out.last().unwrap();
        assert_eq!(launch["success"], false);
        let message = launch["message"].as_str().unwrap();
        assert!(message.starts_with("V6008 - "));
        assert!(message.contains("'scanLimit'"));
    }

    #[test]
    fn serve_when_launch_omits_scan_limit_then_runs_unbounded_until_disconnect() {
        // Absence is the only spelling of "no bound": the session keeps
        // scanning and ends on the client's disconnect, not on its own.
        let (_file, path) = single_instance_debug_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "disconnect"}),
        ]);
        assert_eq!(responses(&out, "launch")[0]["success"], true);
        assert!(events(&out, "terminated").is_empty());
        assert_eq!(responses(&out, "disconnect")[0]["success"], true);
    }

    #[test]
    fn serve_when_pause_after_initialize_then_request_not_applicable() {
        // `pause` is a modelled-but-cut request: always requestNotApplicable.
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "pause"}),
        ]);
        let pause = out.last().unwrap();
        assert_eq!(pause["command"], "pause");
        assert_eq!(pause["success"], false);
        assert_eq!(pause["message"], "requestNotApplicable");
    }

    /// A container whose one program instance runs under task 4, which is
    /// second in the task table, and which records `names` as task names.
    fn container_with_task_names(names: &[(u16, &str)]) -> Container {
        let mut builder = ContainerBuilder::new()
            .add_task(a_task(TaskId::new(9)))
            .add_task(a_task(TaskId::new(4)))
            .add_program_instance(a_program(InstanceId::new(0), TaskId::new(4)));
        for (task_index, name) in names {
            builder = builder.add_task_name(TaskNameEntry {
                task_index: *task_index,
                name: name.to_string(),
            });
        }
        builder.build()
    }

    #[test]
    fn thread_name_when_instance_task_named_then_uses_task_name() {
        let container = container_with_task_names(&[(0, "Other"), (1, "Fast_Task")]);

        assert_eq!(thread_name(&container), "Fast_Task");
    }

    #[test]
    fn thread_name_when_instance_task_unnamed_then_plc() {
        let container = container_with_task_names(&[(0, "Other")]);

        assert_eq!(thread_name(&container), UNNAMED_THREAD);
    }

    #[test]
    fn serve_when_unknown_command_then_request_not_applicable() {
        // A custom request in IronPLC's namespace that the server does not
        // implement (unlike `ironplc/stepScan`, which it does).
        let out = run_server(&[json!({"seq": 1, "type": "request",
                                      "command": "ironplc/forceVariable"})]);
        assert_eq!(out[0]["success"], false);
        assert_eq!(out[0]["message"], "requestNotApplicable");
    }

    #[test]
    fn serve_when_step_scan_before_a_pause_then_request_not_applicable() {
        // Scan stepping is execution control: it needs a live pause to step
        // from, the same as `continue` or `next`.
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "ironplc/stepScan"}),
        ]);
        let step_scan = out.last().unwrap();
        assert_eq!(step_scan["command"], "ironplc/stepScan");
        assert_eq!(step_scan["success"], false);
        assert_eq!(step_scan["message"], "requestNotApplicable");
    }

    #[test]
    fn serve_when_disconnect_after_launch_then_post_launch_loop_tears_down() {
        // Exercise the post-launch loop's requestNotApplicable branch, then
        // disconnect.
        let (_file, path) = single_instance_debug_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "threads"}),
            json!({"seq": 4, "type": "request", "command": "disconnect"}),
        ]);
        // Post-launch `threads` is refused for now.
        let threads = responses(&out, "threads")[0];
        assert_eq!(threads["success"], false);
        assert_eq!(threads["message"], "requestNotApplicable");
        // Then disconnect is honored.
        let disconnect = responses(&out, "disconnect")[0];
        assert_eq!(disconnect["success"], true);
    }

    #[test]
    fn serve_when_stream_ends_without_disconnect_then_returns_ok() {
        // No trailing disconnect: a clean EOF just ends the session.
        let out = run_server(&[json!({"seq": 1, "type": "request", "command": "initialize"})]);
        // Handshake still produced its two messages; the loop returned on EOF.
        assert_eq!(out.len(), 2);
    }

    // -- run/stop loop ------------------------------------------------------

    /// A single-instance container whose **scan** entry function is
    /// [`FunctionId::SCAN`] (named `MAIN`), running `scan_bytecode`; `init`
    /// is a bare `RET_VOID`. The debug section maps each `(offset, line)`
    /// pair in `line_map` to `demo.st`, so tests set breakpoints by source
    /// line against it.
    fn scan_container_file(
        scan_bytecode: &[u8],
        max_stack: u16,
        line_map: &[(u16, u16)],
    ) -> (tempfile::NamedTempFile, String) {
        let mut builder = ContainerBuilder::new()
            .num_variables(1)
            .add_function(FunctionId::INIT, &[0x8C], 0, 1, 0)
            .add_function(FunctionId::SCAN, scan_bytecode, max_stack, 1, 0)
            .max_call_depth(1)
            .add_var_name(a_var_name())
            .add_func_name(FuncNameEntry {
                function_id: FunctionId::SCAN,
                name: "MAIN".into(),
            })
            .add_source_file(demo_source_file())
            .add_task(a_task(TaskId::new(0)))
            .add_program_instance(ProgramInstanceEntry {
                instance_id: InstanceId::new(0),
                task_id: TaskId::new(0),
                entry_function_id: FunctionId::SCAN,
                var_table_offset: 0,
                var_table_count: 1,
                fb_instance_offset: 0,
                fb_instance_count: 0,
                init_function_id: FunctionId::INIT,
            });
        for &(offset, line) in line_map {
            builder = builder.add_line_map_entry(line_entry(FunctionId::SCAN, offset, line));
        }
        let container = builder.build();
        write_container_to_temp(&container)
    }

    /// A single-instance container whose scan increments `x` (`var[0]`, a
    /// DINT) by one each cycle, then `RET_VOID`. The increment statement is
    /// source line 10 (offset 0) and the `RET_VOID` line 11 (offset 10), so
    /// a breakpoint on line 11 pauses *after* the increment — letting a test
    /// observe the variable evolve across scans.
    fn incrementing_scan_container_file() -> (tempfile::NamedTempFile, String) {
        incrementing_scan_container_with_task(a_task(TaskId::new(0)))
    }

    /// [`incrementing_scan_container_file`] with a caller-chosen task entry, so
    /// a test can pick whether the program declares a cycle time.
    fn incrementing_scan_container_with_task(task: TaskEntry) -> (tempfile::NamedTempFile, String) {
        #[rustfmt::skip]
        let scan: Vec<u8> = vec![
            0x0C, 0x00, 0x00, // LOAD_VAR_I32  var[0]   (offset 0, line 10)
            0x00, 0x00, 0x00, // LOAD_CONST_I32 pool[0] (1)
            0x20,             // ADD_I32
            0x10, 0x00, 0x00, // STORE_VAR_I32 var[0]   (offset 7)
            0x8C,             // RET_VOID               (offset 10, line 11)
        ];
        let container = ContainerBuilder::new()
            .num_variables(1)
            .add_i32_constant(1)
            .add_function(FunctionId::INIT, &[0x8C], 0, 1, 0)
            .add_function(FunctionId::SCAN, &scan, 2, 1, 0)
            .max_call_depth(1)
            .add_var_name(a_var_name())
            .add_func_name(FuncNameEntry {
                function_id: FunctionId::SCAN,
                name: "MAIN".into(),
            })
            .add_source_file(demo_source_file())
            .add_line_map_entry(line_entry(FunctionId::SCAN, 0, 10))
            .add_line_map_entry(line_entry(FunctionId::SCAN, 10, 11))
            .add_task(task)
            .add_program_instance(ProgramInstanceEntry {
                instance_id: InstanceId::new(0),
                task_id: TaskId::new(0),
                entry_function_id: FunctionId::SCAN,
                var_table_offset: 0,
                var_table_count: 1,
                fb_instance_offset: 0,
                fb_instance_count: 0,
                init_function_id: FunctionId::INIT,
            })
            .build();
        write_container_to_temp(&container)
    }

    /// All response messages for `command`, in order.
    fn responses<'a>(out: &'a [Value], command: &str) -> Vec<&'a Value> {
        out.iter()
            .filter(|m| m["type"] == "response" && m["command"] == command)
            .collect()
    }

    /// All event messages named `event`, in order.
    fn events<'a>(out: &'a [Value], event: &str) -> Vec<&'a Value> {
        out.iter()
            .filter(|m| m["type"] == "event" && m["event"] == event)
            .collect()
    }

    /// Index of the first message matching `pred`, for ordering assertions.
    fn index_of(out: &[Value], pred: impl Fn(&Value) -> bool) -> usize {
        out.iter().position(pred).unwrap()
    }

    /// The same container as [`scan_container_file`], but with a task that
    /// declares an `INTERVAL` — so the session has a cycle time to work from
    /// and assumes nothing.
    fn cyclic_scan_container_file() -> (tempfile::NamedTempFile, String) {
        let container = ContainerBuilder::new()
            .num_variables(1)
            .add_function(FunctionId::INIT, &[0x8C], 0, 1, 0)
            .add_function(FunctionId::SCAN, &[0x8C], 0, 1, 0)
            .max_call_depth(1)
            .add_var_name(a_var_name())
            .add_func_name(FuncNameEntry {
                function_id: FunctionId::SCAN,
                name: "MAIN".into(),
            })
            .add_source_file(demo_source_file())
            .add_line_map_entry(line_entry(FunctionId::SCAN, 0, 10))
            .add_task(TaskEntry {
                task_type: TaskType::Cyclic,
                interval_us: 100_000,
                ..a_task(TaskId::new(0))
            })
            .add_program_instance(a_program(InstanceId::new(0), TaskId::new(0)))
            .build();
        write_container_to_temp(&container)
    }

    /// The `output` event bodies the session wrote to the debug console.
    fn console_lines(out: &[Value]) -> Vec<String> {
        events(out, "output")
            .iter()
            .filter(|e| e["body"]["category"] == "console")
            .map(|e| e["body"]["output"].as_str().unwrap_or("").to_string())
            .collect()
    }

    #[test]
    fn serve_when_freewheeling_program_then_reports_assumed_cycle_time() {
        // A program with no INTERVAL has no cycle time of its own, so the
        // session assumes one — and has to say so, because every timer in the
        // program elapses on that assumption.
        let (_file, path) = scan_container_file(&[0x8C], 0, &[(0, 10)]);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 1}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "disconnect"}),
        ]);

        let lines = console_lines(&out);
        assert_eq!(lines.len(), 1, "console: {lines:?}");
        assert!(lines[0].contains("100 ms"), "console: {lines:?}");
        assert!(
            lines[0].contains("launch configuration"),
            "the notice says where to change it: {lines:?}"
        );
    }

    #[test]
    fn serve_when_freewheeling_interval_supplied_then_reports_that_cycle_time() {
        let (_file, path) = scan_container_file(&[0x8C], 0, &[(0, 10)]);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 1,
                                 "freewheelingIntervalMs": 5}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "disconnect"}),
        ]);

        let lines = console_lines(&out);
        assert!(lines[0].contains("5 ms"), "console: {lines:?}");
    }

    #[test]
    fn serve_when_freewheeling_interval_out_of_range_then_reports_the_default() {
        // A typo in a launch configuration should not stop the session from
        // starting, but the notice still reports what was actually used.
        let (_file, path) = scan_container_file(&[0x8C], 0, &[(0, 10)]);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 1,
                                 "freewheelingIntervalMs": 0}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "disconnect"}),
        ]);

        assert_eq!(responses(&out, "launch")[0]["success"], true);
        let lines = console_lines(&out);
        assert!(lines[0].contains("100 ms"), "console: {lines:?}");
    }

    #[test]
    fn serve_when_cyclic_program_then_assumes_nothing() {
        let (_file, path) = cyclic_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 1}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "disconnect"}),
        ]);

        assert!(console_lines(&out).is_empty());
    }

    #[test]
    fn serve_when_no_breakpoints_and_scan_limit_then_runs_to_bound_and_terminates() {
        // With no breakpoint, `scanLimit` is what bounds the run: the loop keeps
        // scanning until `scan_count` reaches it (without a bound this program
        // would scan forever, as the single-threaded loop has no `pause`).
        let (_file, path) = scan_container_file(&[0x8C], 0, &[(0, 10)]);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 1}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "disconnect"}),
        ]);
        assert_eq!(responses(&out, "configurationDone")[0]["success"], true);
        // The scan bound is reached → a single terminated event, then disconnect.
        assert_eq!(events(&out, "terminated").len(), 1);
        assert_eq!(responses(&out, "disconnect")[0]["success"], true);
        // terminated precedes the disconnect response.
        let terminated_at = index_of(&out, |m| m["event"] == "terminated");
        let disconnect_at = index_of(&out, |m| m["command"] == "disconnect");
        assert!(terminated_at < disconnect_at);
    }

    #[test]
    fn serve_when_breakpoint_then_stops_inspects_continues_and_terminates() {
        let (_file, path) = scan_container_file(&[0x8C], 0, &[(0, 10)]);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 1}}),
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": 10}]}}),
            json!({"seq": 4, "type": "request", "command": "configurationDone"}),
            json!({"seq": 5, "type": "request", "command": "threads"}),
            json!({"seq": 6, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "scopes",
                   "arguments": {"frameId": 0}}),
            json!({"seq": 8, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 1}}),
            json!({"seq": 9, "type": "request", "command": "continue",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 10, "type": "request", "command": "disconnect"}),
        ]);

        // The breakpoint is verified back to the client at its bound line.
        let sbp = responses(&out, "setBreakpoints");
        assert_eq!(sbp[0]["body"]["breakpoints"][0]["verified"], true);
        assert_eq!(sbp[0]["body"]["breakpoints"][0]["line"], 10);

        // The VM stops at the breakpoint before running to completion.
        let stopped = events(&out, "stopped");
        assert_eq!(stopped.len(), 1);
        assert_eq!(stopped[0]["body"]["reason"], "breakpoint");
        assert_eq!(stopped[0]["body"]["threadId"], 1);

        // One synthetic thread.
        assert_eq!(responses(&out, "threads")[0]["body"]["threads"][0]["id"], 1);
        // The fixture records no task name, so the thread keeps the fallback.
        assert_eq!(
            responses(&out, "threads")[0]["body"]["threads"][0]["name"],
            UNNAMED_THREAD
        );

        // The stack has the single scan frame, resolved to its POU name and
        // source location.
        let st = responses(&out, "stackTrace");
        assert_eq!(st[0]["body"]["stackFrames"].as_array().unwrap().len(), 1);
        assert_eq!(st[0]["body"]["stackFrames"][0]["name"], "MAIN");
        assert_eq!(st[0]["body"]["stackFrames"][0]["line"], 10);
        assert_eq!(st[0]["body"]["stackFrames"][0]["source"]["path"], "demo.st");

        // One scope, whose handle enumerates the variables.
        let sc = responses(&out, "scopes");
        assert_eq!(
            sc[0]["body"]["scopes"][0]["variablesReference"],
            PROGRAM_REF
        );

        // The single program variable is rendered with its source name and
        // declared type.
        let vars = responses(&out, "variables");
        assert_eq!(vars[0]["body"]["variables"][0]["name"], "x");
        assert_eq!(vars[0]["body"]["variables"][0]["type"], "DINT");

        // Continue resumes, past the breakpoint, to completion.
        assert_eq!(
            responses(&out, "continue")[0]["body"]["allThreadsContinued"],
            true
        );
        assert_eq!(events(&out, "terminated").len(), 1);

        // Ordering: stop before inspection, terminate after continue.
        let stopped_at = index_of(&out, |m| m["event"] == "stopped");
        let stacktrace_at = index_of(&out, |m| m["command"] == "stackTrace");
        let continue_at = index_of(&out, |m| m["command"] == "continue");
        let terminated_at = index_of(&out, |m| m["event"] == "terminated");
        assert!(stopped_at < stacktrace_at);
        assert!(continue_at < terminated_at);
    }

    #[test]
    fn serve_when_breakpoint_then_refires_every_scan_and_variable_evolves() {
        // The core Phase 4c behavior: the loop keeps scanning, so a breakpoint
        // fires once per scan and `var[0]` grows across cycles (1, 2, 3, …).
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            // Breakpoint on the RET_VOID line, after the increment statement.
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": 11}]}}),
            json!({"seq": 4, "type": "request", "command": "configurationDone"}),
            // Scan 1 paused: inspect, then continue to scan 2.
            json!({"seq": 5, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 1}}),
            json!({"seq": 6, "type": "request", "command": "continue",
                   "arguments": {"threadId": 1}}),
            // Scan 2 paused: inspect, then continue to scan 3.
            json!({"seq": 7, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 1}}),
            json!({"seq": 8, "type": "request", "command": "continue",
                   "arguments": {"threadId": 1}}),
            // Scan 3 paused: inspect, then tear down.
            json!({"seq": 9, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 1}}),
            json!({"seq": 10, "type": "request", "command": "disconnect"}),
        ]);

        // A breakpoint stop for each of the three scans (no `terminated`).
        assert_eq!(events(&out, "stopped").len(), 3);
        assert!(events(&out, "terminated").is_empty());
        for stopped in events(&out, "stopped") {
            assert_eq!(stopped["body"]["reason"], "breakpoint");
        }

        // The variable increments once per scan: 1, then 2, then 3.
        let vars = responses(&out, "variables");
        assert_eq!(vars.len(), 3);
        assert_eq!(vars[0]["body"]["variables"][0]["value"], "1");
        assert_eq!(vars[1]["body"]["variables"][0]["value"], "2");
        assert_eq!(vars[2]["body"]["variables"][0]["value"], "3");
    }

    #[test]
    fn serve_when_stop_on_entry_then_pauses_before_first_instruction() {
        // `stopOnEntry` pauses before any logic runs, so the incrementing
        // scan has not yet touched `var[0]` (still 0) at the entry stop.
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 1}}),
            json!({"seq": 5, "type": "request", "command": "disconnect"}),
        ]);

        let stopped = events(&out, "stopped");
        assert_eq!(stopped.len(), 1);
        assert_eq!(stopped[0]["body"]["reason"], "entry");
        // No logic has run yet: the increment has not happened.
        let vars = responses(&out, "variables");
        assert_eq!(vars[0]["body"]["variables"][0]["value"], "0");
    }

    #[test]
    fn serve_when_runtime_scope_at_entry_then_reports_no_completed_scans() {
        // `scan_count` counts *completed* cycles, so the entry stop -- which
        // happens before the first cycle runs -- reports 0. A falsy check
        // somewhere in the chain would render this as absent instead of zero.
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 5, "type": "request", "command": "disconnect"}),
        ]);

        let vars = responses(&out, "variables");
        assert_eq!(vars.len(), 1);
        assert_eq!(vars[0]["body"]["variables"][0]["name"], "scanCount");
        assert_eq!(vars[0]["body"]["variables"][0]["value"], "0");
    }

    #[test]
    fn serve_when_scopes_requested_then_offers_variables_and_runtime() {
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "scopes",
                   "arguments": {"frameId": 0}}),
            json!({"seq": 5, "type": "request", "command": "disconnect"}),
        ]);

        let scopes = &responses(&out, "scopes")[0]["body"]["scopes"];
        // Not "Variables" -- that would render as Variables > Variables inside
        // the client's variables pane.
        assert_eq!(scopes[0]["name"], "Program");
        assert_eq!(scopes[1]["name"], "Runtime");
        // The two scopes must be addressable independently.
        assert_ne!(
            scopes[0]["variablesReference"],
            scopes[1]["variablesReference"]
        );
    }

    #[test]
    fn serve_when_runtime_scope_expanded_then_shows_scan_count_advancing() {
        // The Runtime scope is what replaces the old "show scan count" button:
        // the client re-reads it at each stop, so the value must track cycles.
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": 11}]}}),
            json!({"seq": 4, "type": "request", "command": "configurationDone"}),
            json!({"seq": 5, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 6, "type": "request", "command": "continue",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 8, "type": "request", "command": "disconnect"}),
        ]);

        let vars = responses(&out, "variables");
        for scope in &vars {
            assert_eq!(scope["body"]["variables"][0]["name"], "scanCount");
            assert_eq!(scope["body"]["variables"][0]["type"], "ULINT");
        }
        let first: u64 = vars[0]["body"]["variables"][0]["value"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let second: u64 = vars[1]["body"]["variables"][0]["value"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(second, first + 1, "runtime scan count must advance a cycle");
    }

    #[test]
    fn serve_when_runtime_scope_at_entry_then_reports_zero_uptime() {
        // The container under test declares no uptime globals, so the program
        // itself cannot read the clock -- the VM tracks it regardless, which is
        // the whole point of the entry. At the entry stop no scan has started,
        // so it is 0.
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 5, "type": "request", "command": "disconnect"}),
        ]);

        let uptime = &responses(&out, "variables")[0]["body"]["variables"][1];
        assert_eq!(uptime["name"], "systemUptime");
        assert_eq!(uptime["type"], "LINT");
        assert_eq!(uptime["value"], "0");
    }

    #[test]
    fn serve_when_runtime_scope_expanded_then_shows_system_uptime_advancing() {
        // Time must be observable from one stop to the next; how *fast* it
        // advances is the debug driver's business (issue #1397), so this only
        // asserts that it moves forward.
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": 11}]}}),
            json!({"seq": 4, "type": "request", "command": "configurationDone"}),
            json!({"seq": 5, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 6, "type": "request", "command": "continue",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 8, "type": "request", "command": "disconnect"}),
        ]);

        let vars = responses(&out, "variables");
        let uptime_of = |scope: &Value| -> i64 {
            let entry = &scope["body"]["variables"][1];
            assert_eq!(entry["name"], "systemUptime");
            assert_eq!(entry["type"], "LINT");
            entry["value"].as_str().unwrap().parse().unwrap()
        };
        assert!(
            uptime_of(vars[1]) > uptime_of(vars[0]),
            "runtime uptime must advance between stops"
        );
    }

    /// Drives the incrementing container on a cyclic task at `interval_us`,
    /// with a breakpoint on `line` and `body` between `configurationDone` and
    /// `disconnect`.
    ///
    /// The container's scan maps offset 0 to line 10 and its `RET_VOID` to line
    /// 11, so a breakpoint on line 11 puts each stop one whole scan after the
    /// last, and one on line 10 stops before the cycle's work.
    fn timed_session(interval_us: u64, line: i64, body: &[Value]) -> Vec<Value> {
        let (_file, path) = incrementing_scan_container_with_task(TaskEntry {
            task_type: TaskType::Cyclic,
            interval_us,
            ..a_task(TaskId::new(0))
        });
        let mut msgs = vec![
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": line}]}}),
            json!({"seq": 4, "type": "request", "command": "configurationDone"}),
        ];
        msgs.extend(body.iter().cloned());
        msgs.push(json!({"seq": 90, "type": "request", "command": "disconnect"}));
        run_server(&msgs)
    }

    /// A `continue` request, then a read of the Runtime scope at the next stop.
    fn resume_and_read_uptime(seq: i64) -> [Value; 2] {
        [
            json!({"seq": seq, "type": "request", "command": "continue",
                   "arguments": {"threadId": 1}}),
            json!({"seq": seq + 1, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
        ]
    }

    /// The `systemUptime` value, in milliseconds, from each `variables`
    /// response in order.
    fn uptimes(out: &[Value]) -> Vec<i64> {
        responses(out, "variables")
            .iter()
            .map(|scope| {
                let entry = &scope["body"]["variables"][1];
                assert_eq!(entry["name"], "systemUptime");
                entry["value"].as_str().unwrap().parse().unwrap()
            })
            .collect()
    }

    #[test]
    fn serve_when_task_declares_interval_then_uptime_advances_by_that_interval() {
        // Issue #1397: program time advanced a flat 1 ms per scan whatever the
        // task declared, so a timer elapsed after a scan count unrelated to the
        // configuration. The rate is the task's, which is also the rate `run`
        // works from, so the two agree on when a timer elapses.
        let mut body = vec![json!({"seq": 5, "type": "request", "command": "variables",
                                   "arguments": {"variablesReference": 2}})];
        body.extend(resume_and_read_uptime(6));
        let out = timed_session(100_000, 11, &body);

        assert_eq!(
            uptimes(&out),
            vec![0, 100],
            "the first scan runs at time zero and each scan is one 100 ms cycle"
        );
    }

    #[test]
    fn serve_when_scan_pauses_midway_then_next_scan_advances_one_interval() {
        // A round that paused mid-scan ran no cycle, so it must not move the
        // clock: otherwise a timer would depend on how many times the user
        // stopped, and the scan after a breakpoint would start late. The stop
        // is on the scan's first line and the step lands on its second, so no
        // cycle finishes between the two readings.
        let mut body = vec![
            json!({"seq": 5, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 6, "type": "request", "command": "next",
                   "arguments": {"threadId": 1}}),
        ];
        body.extend(resume_and_read_uptime(7));
        let out = timed_session(100_000, 10, &body);

        assert_eq!(
            uptimes(&out),
            vec![0, 100],
            "one cycle ran, so program time moved one interval; the breakpoint \
             and the step in between moved it none"
        );
    }

    #[test]
    fn serve_when_task_interval_is_zero_then_falls_back_to_the_assumed_rate() {
        // A task table that names no positive rate says nothing about how fast
        // to scan, which is the freewheeling situation under another name. A
        // frozen clock would stop every timer without saying why.
        let out = timed_session(0, 11, &resume_and_read_uptime(5));

        assert_eq!(
            uptimes(&out),
            vec![DEFAULT_FREEWHEELING_INTERVAL.as_millis() as i64]
        );
    }

    #[test]
    fn serve_when_variables_reference_unknown_then_returns_no_variables() {
        // A handle the server never issued must not fall back to the program
        // variables, which is what the pre-Runtime-scope code did.
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 99}}),
            json!({"seq": 5, "type": "request", "command": "disconnect"}),
        ]);

        let vars = responses(&out, "variables");
        assert_eq!(vars[0]["success"], true);
        assert_eq!(vars[0]["body"]["variables"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn serve_when_setbreakpoints_line_unresolvable_then_reports_unverified() {
        // A line past the last executable line has nothing to snap to.
        let (_file, path) = scan_container_file(&[0x8C], 0, &[(0, 10)]);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": 9999}, {"line": 65546},
                                                 {"line": 10}]}}),
            json!({"seq": 4, "type": "request", "command": "disconnect"}),
        ]);
        let sbp = responses(&out, "setBreakpoints");
        let bps = &sbp[0]["body"]["breakpoints"];
        assert_eq!(bps[0]["verified"], false);
        assert!(bps[0]["message"].is_string());
        // A line beyond what the debug section can represent is rejected at
        // the serde boundary, and its line is omitted rather than truncated.
        assert_eq!(bps[1]["verified"], false);
        assert!(bps[1].get("line").is_none());
        // The malformed entries do not sink the valid one alongside them.
        assert_eq!(bps[2]["verified"], true);
        assert_eq!(bps[2]["line"], 10);
    }

    /// The `setBreakpoints` request for one source file.
    fn set_breakpoints_request(seq: i64, path: &str, lines: &[i64]) -> Value {
        let breakpoints: Vec<Value> = lines.iter().map(|line| json!({"line": line})).collect();
        json!({"seq": seq, "type": "request", "command": "setBreakpoints",
               "arguments": {"source": {"path": path}, "breakpoints": breakpoints}})
    }

    /// A scan whose division on line 11 traps. The division is the last
    /// instruction of its line, so an offset past it reports line 12.
    fn trapping_scan_container_file() -> (tempfile::NamedTempFile, String) {
        #[rustfmt::skip]
        let scan: Vec<u8> = vec![
            opcode::LOAD_TRUE,                 // offset 0, line 10
            opcode::STORE_VAR_I32, 0x00, 0x00,
            opcode::LOAD_VAR_I32, 0x00, 0x00,  // offset 4, line 11
            opcode::LOAD_FALSE,
            opcode::DIV_I32,
            opcode::STORE_VAR_I32, 0x00, 0x00, // offset 9, line 12
            opcode::RET_VOID,
        ];
        scan_container_file(&scan, 2, &[(0, 10), (4, 11), (9, 12)])
    }

    #[test]
    fn serve_when_scan_traps_then_stops_with_exception_and_message() {
        let (_file, path) = trapping_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "disconnect"}),
        ]);

        let message = "V4001 - runtime error: divide by zero (task 0, instance 0)";
        let stopped = events(&out, "stopped");
        assert_eq!(stopped.len(), 1, "messages: {out:?}");
        assert_eq!(stopped[0]["body"]["reason"], "exception");
        assert_eq!(stopped[0]["body"]["threadId"], THREAD_ID);
        assert_eq!(stopped[0]["body"]["text"], message);
        // The debug console carries the message too.
        assert!(events(&out, "output").iter().any(|e| {
            e["body"]["category"] == "stderr" && e["body"]["output"] == format!("{message}\n")
        }));
        // The session stays open until the client ends it.
        assert!(events(&out, "terminated").is_empty());
        assert_eq!(responses(&out, "disconnect")[0]["success"], true);
    }

    #[test]
    fn serve_when_scan_traps_then_inspection_shows_the_failing_line_and_values() {
        let (_file, path) = trapping_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "threads"}),
            json!({"seq": 5, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 6, "type": "request", "command": "scopes",
                   "arguments": {"frameId": 0}}),
            json!({"seq": 7, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": PROGRAM_REF}}),
            json!({"seq": 8, "type": "request", "command": "disconnect"}),
        ]);

        assert_eq!(responses(&out, "threads")[0]["success"], true);
        let frames = &responses(&out, "stackTrace")[0]["body"]["stackFrames"];
        assert_eq!(frames.as_array().unwrap().len(), 1);
        assert_eq!(frames[0]["name"], "MAIN");
        assert_eq!(frames[0]["line"], 11);
        assert_eq!(responses(&out, "scopes")[0]["success"], true);
        // Line 10 ran, so its store is visible.
        let variables = &responses(&out, "variables")[0]["body"]["variables"];
        assert_eq!(variables[0]["value"], "1");
    }

    #[test]
    fn serve_when_scan_trapped_then_execution_control_refused() {
        let (_file, path) = trapping_scan_container_file();
        let mut requests = vec![
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
        ];
        let refused = ["continue", "next", "stepIn", "stepOut", "ironplc/stepScan"];
        requests.extend(refused.iter().map(|command| {
            json!({"seq": 4, "type": "request", "command": command,
                   "arguments": {"threadId": 1}})
        }));
        requests.push(json!({"seq": 5, "type": "request", "command": "disconnect"}));

        let out = run_server(&requests);

        for command in refused {
            let response = responses(&out, command)[0];
            assert_eq!(response["success"], false, "{command}");
            assert_eq!(response["message"], REQUEST_NOT_APPLICABLE, "{command}");
        }
        // None of them ran the program again.
        assert_eq!(events(&out, "stopped").len(), 1);
        assert_eq!(responses(&out, "disconnect")[0]["success"], true);
    }

    #[test]
    fn serve_when_other_source_sets_breakpoints_then_keeps_first_sources_breakpoints() {
        // VS Code sends one `setBreakpoints` per file that has breakpoints in
        // the workspace, whether or not the program was built from that file.
        // The request for a file the program does not contain must not drop
        // the breakpoints an earlier request bound.
        let (_file, path) = scan_container_file(&MULTI_STATEMENT_SCAN, 1, &MULTI_STATEMENT_LINES);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 1}}),
            set_breakpoints_request(3, "demo.st", &[11]),
            set_breakpoints_request(4, "other.st", &[12]),
            json!({"seq": 5, "type": "request", "command": "configurationDone"}),
            json!({"seq": 6, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "disconnect"}),
        ]);

        let sbp = responses(&out, "setBreakpoints");
        assert_eq!(sbp[0]["body"]["breakpoints"][0]["verified"], true);
        assert_eq!(sbp[1]["body"]["breakpoints"][0]["verified"], false);

        let stopped = events(&out, "stopped");
        assert_eq!(stopped.len(), 1);
        assert_eq!(stopped[0]["body"]["reason"], "breakpoint");
        assert_eq!(
            responses(&out, "stackTrace")[0]["body"]["stackFrames"][0]["line"],
            11
        );
    }

    #[test]
    fn serve_when_same_source_sets_breakpoints_again_then_replaces_them() {
        // The request carries the file's complete set, so a line missing from
        // the second request is a breakpoint the user removed.
        let (_file, path) = scan_container_file(&MULTI_STATEMENT_SCAN, 1, &MULTI_STATEMENT_LINES);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 1}}),
            set_breakpoints_request(3, "demo.st", &[11]),
            set_breakpoints_request(4, "demo.st", &[13]),
            json!({"seq": 5, "type": "request", "command": "configurationDone"}),
            json!({"seq": 6, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "continue",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 8, "type": "request", "command": "disconnect"}),
        ]);

        assert_eq!(events(&out, "stopped").len(), 1);
        assert_eq!(
            responses(&out, "stackTrace")[0]["body"]["stackFrames"][0]["line"],
            13
        );
        assert_eq!(events(&out, "terminated").len(), 1);
    }

    /// A scan of four single-byte-operand statements at the same call depth,
    /// then `RET_VOID`, needing no constant pool: `LOAD_VAR var[0]; STORE_VAR
    /// var[0]; LOAD_VAR var[0]; STORE_VAR var[0]; RET_VOID`. Statement starts
    /// land at offsets 0, 3, 6, 9, 12 — so a step advances the paused pc by one
    /// statement each time.
    const MULTI_STATEMENT_SCAN: [u8; 13] = [
        0x0C, 0x00, 0x00, // LOAD_VAR_I32  var[0]  (offset 0)
        0x10, 0x00, 0x00, // STORE_VAR_I32 var[0]  (offset 3)
        0x0C, 0x00, 0x00, // LOAD_VAR_I32  var[0]  (offset 6)
        0x10, 0x00, 0x00, // STORE_VAR_I32 var[0]  (offset 9)
        0x8C, // RET_VOID                          (offset 12)
    ];

    /// Line map for [`MULTI_STATEMENT_SCAN`]: one source line per statement,
    /// lines 10–14 of `demo.st`.
    const MULTI_STATEMENT_LINES: [(u16, u16); 5] = [(0, 10), (3, 11), (6, 12), (9, 13), (12, 14)];

    #[test]
    fn serve_when_step_over_then_advances_paused_pc_statement_by_statement() {
        // From a breakpoint on the first statement, each `next` lands on the
        // next line. The paused source line is read back via `stackTrace`.
        let (_file, path) = scan_container_file(&MULTI_STATEMENT_SCAN, 1, &MULTI_STATEMENT_LINES);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path}}),
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": 10}]}}),
            json!({"seq": 4, "type": "request", "command": "configurationDone"}),
            json!({"seq": 5, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 6, "type": "request", "command": "next",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 8, "type": "request", "command": "next",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 9, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 10, "type": "request", "command": "disconnect"}),
        ]);

        // Breakpoint stop, then a step stop for each `next`.
        let stopped = events(&out, "stopped");
        assert_eq!(stopped.len(), 3);
        assert_eq!(stopped[0]["body"]["reason"], "breakpoint");
        assert_eq!(stopped[1]["body"]["reason"], "step");
        assert_eq!(stopped[2]["body"]["reason"], "step");

        // The paused line advances one statement per step: 10 → 11 → 12.
        let st = responses(&out, "stackTrace");
        assert_eq!(st[0]["body"]["stackFrames"][0]["line"], 10);
        assert_eq!(st[1]["body"]["stackFrames"][0]["line"], 11);
        assert_eq!(st[2]["body"]["stackFrames"][0]["line"], 12);

        for n in responses(&out, "next") {
            assert_eq!(n["success"], true);
        }
    }

    #[test]
    fn serve_when_step_over_line_of_several_instructions_then_lands_on_next_line() {
        // Four instructions on line 10, then one on line 11: a step moves by
        // line, however many instructions the line compiled to.
        let (_file, path) = scan_container_file(&MULTI_STATEMENT_SCAN, 1, &[(0, 10), (12, 11)]);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "next",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 5, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 6, "type": "request", "command": "disconnect"}),
        ]);

        assert_eq!(events(&out, "stopped")[1]["body"]["reason"], "step");
        assert_eq!(
            responses(&out, "stackTrace")[0]["body"]["stackFrames"][0]["line"],
            11
        );
    }

    #[test]
    fn serve_when_step_over_last_line_then_lands_at_start_of_next_scan() {
        // The scan ends before the step finds another line. Dropping the step
        // there would leave the program running with nothing to stop it.
        let (_file, path) = scan_container_file(&MULTI_STATEMENT_SCAN, 1, &MULTI_STATEMENT_LINES);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 5}}),
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": 14}]}}),
            json!({"seq": 4, "type": "request", "command": "configurationDone"}),
            json!({"seq": 5, "type": "request", "command": "next",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 6, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 8, "type": "request", "command": "disconnect"}),
        ]);

        assert_eq!(events(&out, "stopped")[1]["body"]["reason"], "step");
        assert_eq!(
            responses(&out, "stackTrace")[0]["body"]["stackFrames"][0]["line"],
            10
        );
        let scan_count = &responses(&out, "variables")[0]["body"]["variables"][0];
        assert_eq!(scan_count["name"], "scanCount");
        assert_eq!(scan_count["value"], "1");
    }

    #[test]
    fn serve_when_step_in_and_step_out_then_wired_and_resume() {
        // Cover the `stepIn` and `stepOut` handlers. With no callee: `stepIn`
        // lands on the next line; `stepOut` from the sole (entry) frame
        // has no shallower frame to reach, so it runs the scan to completion.
        // `scanLimit: 1` bounds the run so completing that scan terminates the
        // session (rather than continuing into the next scan).
        let (_file, path) = scan_container_file(&MULTI_STATEMENT_SCAN, 1, &MULTI_STATEMENT_LINES);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "scanLimit": 1}}),
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": 10}]}}),
            json!({"seq": 4, "type": "request", "command": "configurationDone"}),
            json!({"seq": 5, "type": "request", "command": "stepIn",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 6, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "stepOut",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 8, "type": "request", "command": "disconnect"}),
        ]);

        // Breakpoint stop, then a step stop from `stepIn` landing on the
        // second statement (line 11).
        let stopped = events(&out, "stopped");
        assert_eq!(stopped.len(), 2);
        assert_eq!(stopped[1]["body"]["reason"], "step");
        assert_eq!(
            responses(&out, "stackTrace")[0]["body"]["stackFrames"][0]["line"],
            11
        );

        // stepOut from the top frame runs the scan to completion.
        assert_eq!(events(&out, "terminated").len(), 1);
        assert_eq!(responses(&out, "stepIn")[0]["success"], true);
        assert_eq!(responses(&out, "stepOut")[0]["success"], true);
    }

    // -- scan stepping (`ironplc/stepScan`) ---------------------------------

    #[test]
    fn serve_when_step_scan_then_stops_at_start_of_next_scan_with_cycle_complete() {
        // The whole point of the command: one press runs the rest of the
        // current cycle and stops at the top of the next, with the finished
        // cycle's values on screen.
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "ironplc/stepScan",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 5, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 6, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 1}}),
            json!({"seq": 7, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 8, "type": "request", "command": "disconnect"}),
        ]);

        assert_eq!(responses(&out, "ironplc/stepScan")[0]["success"], true);

        // The entry stop, then the scan step's landing -- reported as a step.
        let stopped = events(&out, "stopped");
        assert_eq!(stopped.len(), 2);
        assert_eq!(stopped[0]["body"]["reason"], "entry");
        assert_eq!(stopped[1]["body"]["reason"], "step");
        assert!(events(&out, "terminated").is_empty());

        // The stop has a live frame at the first statement of the new scan --
        // not the frame-less scan boundary, where a client would show no call
        // stack and no variables.
        let st = responses(&out, "stackTrace");
        assert_eq!(st[0]["body"]["stackFrames"].as_array().unwrap().len(), 1);
        assert_eq!(st[0]["body"]["stackFrames"][0]["name"], "MAIN");
        assert_eq!(st[0]["body"]["stackFrames"][0]["line"], 10);

        // One full cycle ran: the increment landed and the count advanced.
        let vars = responses(&out, "variables");
        assert_eq!(vars[0]["body"]["variables"][0]["name"], "x");
        assert_eq!(vars[0]["body"]["variables"][0]["value"], "1");
        assert_eq!(vars[1]["body"]["variables"][0]["name"], "scanCount");
        assert_eq!(vars[1]["body"]["variables"][0]["value"], "1");
    }

    #[test]
    fn serve_when_step_scan_repeatedly_then_advances_exactly_one_cycle_each_time() {
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "ironplc/stepScan",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 5, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 6, "type": "request", "command": "ironplc/stepScan",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 8, "type": "request", "command": "ironplc/stepScan",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 9, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 10, "type": "request", "command": "disconnect"}),
        ]);

        // Entry stop plus one landing per press.
        assert_eq!(events(&out, "stopped").len(), 4);
        let counts: Vec<&str> = responses(&out, "variables")
            .iter()
            .map(|v| v["body"]["variables"][0]["value"].as_str().unwrap())
            .collect();
        assert_eq!(counts, ["1", "2", "3"], "one cycle per press, never two");
    }

    #[test]
    fn serve_when_step_scan_lands_then_a_following_step_advances_one_statement() {
        // The landing must leave a usable pause position. Stopping at the
        // frame-less scan boundary instead would seed the next step from
        // `(depth 0, offset 0)` -- the first statement -- so `next` would skip
        // it and land on the second.
        let (_file, path) = scan_container_file(&MULTI_STATEMENT_SCAN, 1, &MULTI_STATEMENT_LINES);
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "ironplc/stepScan",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 5, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 6, "type": "request", "command": "next",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 8, "type": "request", "command": "disconnect"}),
        ]);

        let st = responses(&out, "stackTrace");
        assert_eq!(st[0]["body"]["stackFrames"][0]["line"], 10);
        assert_eq!(st[1]["body"]["stackFrames"][0]["line"], 11);
    }

    #[test]
    fn serve_when_breakpoint_inside_stepped_scan_then_stops_at_the_breakpoint() {
        // A breakpoint reached while running the cycle out wins and abandons
        // the scan step, the same way one reached mid-`next` does.
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true}}),
            // Line 11 is the RET_VOID, after the increment statement.
            json!({"seq": 3, "type": "request", "command": "setBreakpoints",
                   "arguments": {"source": {"path": "demo.st"},
                                 "breakpoints": [{"line": 11}]}}),
            json!({"seq": 4, "type": "request", "command": "configurationDone"}),
            json!({"seq": 5, "type": "request", "command": "ironplc/stepScan",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 6, "type": "request", "command": "stackTrace",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 7, "type": "request", "command": "variables",
                   "arguments": {"variablesReference": 2}}),
            json!({"seq": 8, "type": "request", "command": "disconnect"}),
        ]);

        let stopped = events(&out, "stopped");
        assert_eq!(stopped.len(), 2);
        assert_eq!(stopped[1]["body"]["reason"], "breakpoint");
        assert_eq!(
            responses(&out, "stackTrace")[0]["body"]["stackFrames"][0]["line"],
            11
        );
        // The cycle never finished, so no scan has completed.
        assert_eq!(
            responses(&out, "variables")[0]["body"]["variables"][0]["value"],
            "0"
        );
    }

    #[test]
    fn serve_when_step_scan_reaches_scan_limit_then_terminates_instead_of_landing() {
        // With one scan left in the bound, the stepped cycle is the last one:
        // there is no next scan to land in, so the session ends.
        let (_file, path) = incrementing_scan_container_file();
        let out = run_server(&[
            json!({"seq": 1, "type": "request", "command": "initialize"}),
            json!({"seq": 2, "type": "request", "command": "launch",
                   "arguments": {"program": path, "stopOnEntry": true,
                                 "scanLimit": 1}}),
            json!({"seq": 3, "type": "request", "command": "configurationDone"}),
            json!({"seq": 4, "type": "request", "command": "ironplc/stepScan",
                   "arguments": {"threadId": 1}}),
            json!({"seq": 5, "type": "request", "command": "disconnect"}),
        ]);

        // Only the entry stop: the scan step terminated rather than landing.
        let stopped = events(&out, "stopped");
        assert_eq!(stopped.len(), 1);
        assert_eq!(stopped[0]["body"]["reason"], "entry");
        assert_eq!(events(&out, "terminated").len(), 1);
    }
}
