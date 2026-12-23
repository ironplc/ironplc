# Design: Running One Task at a Host-Given Time

status: implemented
date: 2026-12-12

## Overview

Several hosts drive IronPLC's VM: OIP controller modules, FMI co-simulation
(planned), the MCP `run` tool, the debugger, the playground, `ironplcvm run`,
the VS Code runner and the IEC conformance suite. The only way any of them
can make the VM execute is
[`VmRunning::run_round`](vm-task-scheduler.md#scheduling-round). It runs
whatever tasks the VM's own scheduler finds due at the uptime the host passes
in.

Some hosts schedule tasks themselves:

- **OIP's controller-module interface** calls `oip_run_task(i)` when *OIP*
  decides task `i` runs, gives simulated time through `now_ns()`, and expects
  task `i` to scan exactly once per call. Running a whole container through
  `run_round` skips calls: a 10 ms task called every 3 ms scans 4 times in 7
  calls, because the scheduler finds it not yet due on the other calls. A
  prototype worked around this through VM internals: one copy of the
  container per task, the task table's enable flag, and `resume`.
- **FMI 3.0 Scheduled Execution** activates a model partition (a task) when
  the importer's clock ticks, not when the model's own scheduler wants to.
- **The debugger and MCP's planned `tasks` option** run or trace one task in
  isolation.

This design adds the API these hosts need: list the tasks a loaded program
has, and run one chosen task exactly once at an uptime the host supplies. It
is one of four parts of a shared VM control core. Advancing to a time
([Advancing to a Host-Given Time](vm-advance-to.md)), instruction budgets and
listing variables are designed separately.

Hosts are not moved onto this API by this design.

### Design principles

- **The host owns time.** The program sees only the `uptime` the host
  passes in, as with `run_round`. The `Clock` argument stays what it is in
  [`run_round`](../../compiler/vm/src/clock.rs): the execution timer for the
  watchdog and the execution statistics. A host with a nanosecond clock, such
  as OIP, converts to microseconds.
- **One task, one scan.** Each call runs the chosen task once, whatever the
  scheduler thinks of it, and nothing else.
- **Same round, smaller.** A `run_task` call is a scheduling round that holds
  exactly one task, with the same phases, statistics and fault behaviour as
  `run_round`.
- **No allocation.** The API borrows from the VM's existing buffers. The VM
  stays `#![no_std]` without `alloc` ([ADR-0010](../adrs/0010-no-std-vm-for-embedded-targets.md))
  and has no `unsafe`.

## Identifying a task

A task is named by its **index**: its position in the container's task table,
counting from 0. Hosts such as OIP number tasks the same way. The task table's
`task_id` is also reported, because fault contexts and `Trap::WatchdogTimeout`
carry it.

## Listing tasks

`VmReady::tasks()` and `VmRunning::tasks()` return an iterator of `TaskInfo`,
one per task. A `TaskInfo` describes the task as declared and does not change
while the VM runs.

**REQ-RTK-vm-001** `tasks()` yields one `TaskInfo` per entry in the loaded task table, in task-table order, and each entry's `index` is its position in that order.

**REQ-RTK-vm-002** A `TaskInfo` reports the task's `task_id`, `priority`, `kind`, `interval` and `watchdog` (each zero when the task has none) and whether the task table marks it enabled at start, as in the task table the VM loaded.

**REQ-RTK-vm-003** `kind` is `TaskType::Cyclic`, `TaskType::Event` or `TaskType::Freewheeling`, the task table's `task_type`. A freewheeling task that the host gave an assumed cycle time before loading ([`resolve_cycle_time`](../../compiler/vm/src/freewheeling.rs)) is reported as the cyclic task it became.

**REQ-RTK-vm-004** `VmReady::tasks()` and `VmRunning::tasks()` of the same loaded container yield equal sequences.

`VmRunning::task_status(index)` returns how a task has run so far, as a
`TaskStatus`:

**REQ-RTK-vm-005** `task_status(index)` returns the task's `scan_count`, `last_execute`, `max_execute` and `overrun_count`, and `next_due` as `Some` for a cyclic task and `None` for any other kind.

**REQ-RTK-vm-006** `task_status(index)` returns `None` when `index` is not a position in the task table.

### Task names

A task-table entry has no name field
([Task Table Format](61131-task-support.md#task-table-format)), so the name
comes from the debug section's TASK_NAME sub-table
([Tag 13](bytecode-container-format.md#sub-table-payload-formats)). A host
that reads only a container, such as `ironplcvm` or the debugger, gets the
names this way. A host whose manifest the compiler writes (such as the
planned OIP target) can take them from the compiler instead.

**REQ-RTK-vm-007** A `TaskInfo`'s `name` is the name the container's TASK_NAME sub-table records for the task's index; when the sub-table holds more than one entry for an index, the first one.

**REQ-RTK-vm-008** A `TaskInfo`'s `name` is `None` when the container records no name for the task: it has no debug section, its debug section has no TASK_NAME sub-table, or the sub-table has no entry for the task's index.

## Running one task

```rust
impl VmRunning<'_> {
    pub fn run_task<C: Clock>(
        &mut self,
        index: usize,
        uptime: Duration,
        clock: &mut C,
    ) -> Result<(), RunTaskError>;
}

pub enum RunTaskError {
    /// `index` is not a position in the task table.
    NoSuchTask(usize),
    /// A debug round is paused mid-scan.
    Paused,
    /// The task trapped; transition with `VmRunning::fault`.
    Fault(FaultContext),
}
```

`run_task` runs one scheduling round that holds only the task at `index`. It
goes through the same phases as a round of `run_round`, in this order:

1. Record `uptime` as the round's uptime, move the VM's `time` forward to it, and write the uptime system
   variables when the container declares them.
2. INPUT_FREEZE (a no-op today, as in `run_round`).
3. EXECUTE: run each of the task's program instances once, in declaration
   order, timed with `clock`.
4. Check the task's watchdog, then record the scan in the task's statistics.
5. OUTPUT_FLUSH (a no-op today, as in `run_round`).
6. Count the round in `VmRunning::scan_count`.

**REQ-RTK-vm-010** `run_task(index, uptime, clock)` runs every program instance of the task at `index` exactly once, in declaration order.

**REQ-RTK-vm-011** `run_task` runs a cyclic task whose next due time is after `uptime`.

**REQ-RTK-vm-012** `run_task` runs a task that the task table marks disabled at start.

**REQ-RTK-vm-013** `run_task` runs an event (`SINGLE`) task.

**REQ-RTK-vm-014** `run_task` runs no program instance of any other task, including a task that is due at `uptime`.

**REQ-RTK-vm-015** After `run_task`, `uptime()` is `uptime`, and when the container declares the uptime system variables they hold `uptime` in milliseconds before the task's instances run.

**REQ-RTK-vm-016** A `run_task` call that completes adds 1 to the task's `scan_count` (saturating at `u64::MAX`), sets its `last_execute` to the execution time `clock` measured, and raises its `max_execute` to that time when it is larger.

**REQ-RTK-vm-017** A `run_task` call that completes adds 1 to `VmRunning::scan_count` (saturating at `u64::MAX`), the same as one round of `run_round`.

**REQ-RTK-vm-018** `run_task(index, uptime, clock)` leaves the VM's `time` ([Advancing to a Host-Given Time](vm-advance-to.md)) at the larger of its previous value and `uptime`, as `run_round` does, so a later `advance_to` does not run a round before it.

**REQ-RTK-vm-019** `run_task` counts whole microseconds, as `run_round` does: it truncates `uptime` to a whole microsecond, and takes an `uptime` past `u64::MAX` microseconds as `u64::MAX` microseconds.

### Faults and refusals

A trap is a fault of the program, so it is reported the way `run_round`
reports it, and the host transitions to `VmFaulted`. A wrong index or a
paused debug round is a mistake of the host, not of the program: it is
refused, and the VM keeps running as if the call had not been made.

**REQ-RTK-vm-020** When an instance of the task traps, `run_task` returns `RunTaskError::Fault` whose context names the trap, the task's `task_id` and that instance's `instance_id`, and the task's later instances do not run.

**REQ-RTK-vm-021** When the task's watchdog is not zero and the execution time `clock` measured exceeds it, `run_task` returns `RunTaskError::Fault` with `Trap::WatchdogTimeout(task_id)`, and the scan is not recorded in the task's statistics.

**REQ-RTK-vm-022** When `index` is not a position in the task table, `run_task` returns `RunTaskError::NoSuchTask(index)` and changes nothing: no instance runs, and the uptime, the scan counts and every variable are unchanged.

**REQ-RTK-vm-023** While a debug round is paused mid-scan, `run_task` returns `RunTaskError::Paused` and changes nothing.

### Determinism

The program's behaviour depends only on `uptime`. `clock` measures how
long the task took, and that affects only the task's execution statistics and
the watchdog.

**REQ-RTK-vm-024** Two VMs that load the same container and receive the same sequence of `run_task` calls with the same indices and uptimes hold the same variable values after each call, whatever their clocks read, as long as no watchdog fires.

## Mixing `run_task` and `run_round`

A host may call both on the same VM. `run_task` and `run_round` share the
task statistics, the uptime and the round counter. A task that the host runs
counts as that task's cycle happening at `uptime`:

**REQ-RTK-vm-030** After `run_task` runs a cyclic task at `uptime`, the task's next due time is `uptime + interval` (saturating at `u64::MAX` microseconds), so `run_round` does not run it again until that time.

**REQ-RTK-vm-031** `run_task` does not change any task's `overrun_count`. An overrun means the VM's own scheduler fell behind, and a host-driven run does not.

**REQ-RTK-vm-032** `run_task` does not change whether a task is enabled. A task that the task table marks disabled stays disabled for `run_round` after `run_task` runs it.

### Event tasks

The scheduler does not yet detect a `SINGLE` trigger's rising edge, and
codegen does not yet emit an event task: it rejects a task that declares
`SINGLE` with P4047. The container format can still hold an event task. For such
a task, the host decides when the event happens and calls `run_task` with
that task.

**REQ-RTK-vm-033** `run_round` never runs an event task, so `run_task` is the only way to run one.
