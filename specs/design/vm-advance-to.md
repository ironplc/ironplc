# Design: Advancing the VM to a Host-Given Time

status: implemented
date: 2026-12-14

## Overview

Every host that runs a program in the VM — `ironplcvm run`, the `run` MCP
tool, the debugger, the playground, the VS Code runner, the IEC conformance
suite, and the planned FMI co-simulation shim
([fmi-co-simulation-support.md](fmi-co-simulation-support.md)) — decides when
the program's tasks run. Each does it with its own loop over
`VmRunning::run_round` and `VmRunning::next_due_us`. The loops differ in small
ways: whether a round due exactly at the end of the run executes, what time a
round runs at, and what happens when nothing is due.

This document specifies `VmRunning::advance_to`, one VM operation that
advances the program from the time it has reached to a time the host gives,
running every task that falls due on the way. A host that owns a timeline —
FMI's `fmi3DoStep(t, h)`, MCP's "run for a simulated duration" — calls it
with the end of the span and gets the same answer as every other host.

Values already have a shared path ([vm-variable-access.md](vm-variable-access.md)).
This is the shared path for time.

### Building On

- [IEC 61131-3 Task Support](61131-task-support.md): the scheduling round —
  which tasks are ready at a time, and the order ready tasks run in.
- [Runtime Execution Model](runtime-execution-model.md): the clock snapshot a
  scan runs against, and the `simulated` clock source this API serves.
- [ADR-0010](../adrs/0010-no-std-vm-for-embedded-targets.md): the VM is
  `no_std` with no allocation and takes no time from the operating system.
- [`freewheeling.rs`](../../compiler/vm/src/freewheeling.rs): a freewheeling
  task's rate under simulated time is an input the host supplies, never one
  the runtime invents.

## Time Model

The VM keeps one value for the host's timeline: **the time it has reached**,
read with `VmRunning::time` as a `core::time::Duration`. Only the host moves it. The
VM reads no clock to decide it, so the same program, the same inputs and the
same sequence of times always give the same result.

The time reached is not the scan clock `VmRunning::uptime` reports. `uptime`
is the time the most recently started scan ran against, and is what the
program reads from `__SYSTEM_UP_TIME`/`__SYSTEM_UP_LTIME`. After an advance
to `t` the time reached is `t`, while `uptime` is the time of the last round
that ran, which is earlier.

Times cross the API as `Duration`, so a host cannot pass milliseconds where
the VM expects microseconds. The scheduler counts whole microseconds — the
unit of the container's task intervals — so the time reached is always a
whole number of microseconds; see [Time Precision](#time-precision).

**REQ-AT-vm-001** `VmReady::start` and `VmReady::resume` both return a VM whose `time` is zero.

**REQ-AT-vm-002** `run_round(u)` and `run_round_debug(u)` leave `time` at the larger of its previous value and `u` microseconds.

Executing a scan takes no time on the host's timeline: a round runs at the
instant a task falls due, and the next round runs at the next instant one
does. The `Clock` passed to `advance_to` is not the timeline. It keeps the
meaning [`clock.rs`](../../compiler/vm/src/clock.rs) gives it for `run_round`:
it times how long each task executes, for the watchdog and the task's
execution statistics.

## The Operation

```rust
impl VmRunning<'_> {
    pub fn time(&self) -> Duration;

    pub fn advance_to<C: Clock>(
        &mut self,
        t: Duration,
        clock: &mut C,
    ) -> Result<AdvanceOutcome, AdvanceError>;
}

pub enum AdvanceOutcome {
    /// The VM reached `t`, running `rounds` rounds on the way.
    Reached { rounds: u64 },
    /// A stop was requested; nothing ran and the time did not move.
    StopRequested,
}

pub enum AdvanceError {
    /// `t` is earlier than the time already reached.
    TimeBeforeReached { reached: Duration, requested: Duration },
    /// An enabled task has no cycle time to schedule it by.
    NoCycleTime(TaskId),
    /// A round trapped. The caller transitions with `VmRunning::fault`.
    Fault { context: FaultContext, at: Duration, rounds: u64 },
}
```

### Rounds

`advance_to(t)` covers the half-open span `[time, t)`. A task due at
`time` runs; a task due at `t` does not. It runs in the advance that starts
at `t`. This is the span the FMI design already gives a `DoStep` from `t_c`
to `t_c + h` (`[t_c, t_c + h)`), and the one the `run` MCP tool uses for a
run of a given duration. It puts inputs and scans in causal order: a host
that writes inputs at `t` and then advances from `t` has the scan at `t` read
them.

**REQ-AT-vm-010** `advance_to(t)` runs one round at each distinct time `d` with `time <= d < t` at which an enabled cyclic task is due, in increasing order of `d`, and passes `d` to the round as its uptime.

**REQ-AT-vm-011** A round runs every task due at its time in the order `run_round` runs them: ascending priority, then ascending task id.

**REQ-AT-vm-012** A task due exactly at `t` does not run in `advance_to(t)`; it runs in the next advance that passes `t`.

**REQ-AT-vm-013** A task due earlier than `time`, which happens when `run_round_debug` moved the time without scheduling it, runs in a round at `time`.

**REQ-AT-vm-014** The `clock` argument times each task exactly as it does in `run_round`, so a task that executes for longer than its watchdog faults the advance with `Trap::WatchdogTimeout`.

### Return and Final Time

**REQ-AT-vm-020** When no round faults, `advance_to(t)` returns `AdvanceOutcome::Reached` with `rounds` equal to the number of rounds it ran, and leaves `time` at `t`.

**REQ-AT-vm-021** When no task is due in `[time, t)`, `advance_to(t)` runs no round, returns `Reached { rounds: 0 }` and leaves `time` at `t`.

**REQ-AT-vm-022** `advance_to(time)` runs no round and returns `Reached { rounds: 0 }`.

**REQ-AT-vm-023** Advancing to `a` and then to `b`, for `a <= b`, runs the same rounds at the same times as advancing to `b` in one call, and leaves the same variable values, scan count and time.

### Time Precision

The time a host passes is a `Duration`, which counts nanoseconds and reaches
far past `u64::MAX` microseconds. `advance_to` brings it into the scheduler's
range before using it, and every time it reports uses the value it used.

**REQ-AT-vm-024** `advance_to(t)` truncates `t` to a whole number of microseconds, so it runs the same rounds as `advance_to` of the truncated time and leaves `time` at the truncated time.

**REQ-AT-vm-025** `advance_to(t)` with `t` past `u64::MAX` microseconds behaves as `advance_to` of `u64::MAX` microseconds.

### Refusals

A refusal changes nothing: no round runs and the time stays where it was.

**REQ-AT-vm-030** `advance_to(t)` with `t` earlier than `time` returns `AdvanceError::TimeBeforeReached` carrying both times, and runs no round.

**REQ-AT-vm-031** `advance_to` returns `AdvanceError::NoCycleTime` naming the first enabled task, in task-table order, that is freewheeling or cyclic with a zero interval, and runs no round.

A round takes no time on the timeline, so a task that is due at every instant
— a freewheeling task, or a cyclic task with no interval — has no list of
times to run at: between any two times it would run without end. Rather than
pick a rate for the program, `advance_to` refuses, consistent with the
recorded decision in `freewheeling.rs` that under simulated time the rate is
an input. A host with a freewheeling program first applies a rate with
`freewheeling::resolve_cycle_time`, as the `run` MCP tool and the debugger
already do. Event tasks are never ready today, so they neither run nor
cause a refusal.

### Faults

A fault stops the advance at the round that trapped. Rounds before it have
completed, and the time stops at the trapping round's time — it does not move
to `t`. The VM is left as `run_round` leaves it after a trap; the caller
moves to `VmFaulted` with `VmRunning::fault`.

**REQ-AT-vm-040** When a round traps, `advance_to` runs no further round and returns `AdvanceError::Fault` with the trap's `FaultContext`, `at` equal to the trapping round's time, and `rounds` equal to the number of rounds that completed before it.

**REQ-AT-vm-041** After a fault, `time` is the trapping round's time.

### Stop Requests

`advance_to` holds the VM mutably for the whole call, so a stop can only be
requested between calls. It is honoured before anything runs.

**REQ-AT-vm-050** When a stop has been requested, `advance_to` runs no round, leaves `time` unchanged and returns `AdvanceOutcome::StopRequested`.

## Advancing by Scan Count

`ironplcvm run --scans N`, the playground's step and the conformance suite
count scans rather than time. A count is not part of this API, because it
does not fall out of it:

- Those hosts run freewheeling programs at times they pick themselves, so they
  supply a rate before `advance_to` can run them at all. With a rate in hand,
  a single-task program's `N` scans are `advance_to(time + N × interval)`.
- With more than one task, "N scans" is ambiguous — N rounds, or N runs of a
  particular task — and no host needs it yet.

## Constraints

The operation is safe Rust in the `no_std` `ironplc-vm` crate, allocates
nothing, and reads no time source; the time comes from the host
([ADR-0010](../adrs/0010-no-std-vm-for-embedded-targets.md)).
