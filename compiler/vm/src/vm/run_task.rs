//! Listing a loaded program's tasks and running one chosen task once, at an
//! uptime the host supplies.
//!
//! [`run_round`](VmRunning::run_round) runs whatever tasks the VM's own
//! scheduler finds due. A host that schedules tasks itself, such as an OIP
//! controller module or an FMI importer, instead calls
//! [`run_task`](VmRunning::run_task) for the task it wants. See
//! `specs/design/vm-run-task.md`.

use core::fmt;
use core::time::Duration;

use ironplc_container::{Container, TaskId, TaskType};

use super::{FaultContext, Phase, VmReady, VmRunning};
use crate::clock::{whole_micros, Clock};
use crate::scheduler::{TaskScheduler, TaskState};

/// A task of the loaded program, as its task table declares it.
///
/// None of these values changes while the VM runs; how the task has run so
/// far is a [`TaskStatus`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskInfo<'a> {
    /// The task's position in the task table, counting from 0. This is the
    /// index [`VmRunning::run_task`] takes.
    pub index: usize,
    /// The task's name as the source declares it, from the debug section's
    /// TASK_NAME sub-table; `None` when the container records no name for
    /// it (no debug section, a container written before the sub-table
    /// existed, or the implicit task of a program without a
    /// `CONFIGURATION`).
    pub name: Option<&'a str>,
    /// The task's identifier in the task table, which fault contexts and
    /// `Trap::WatchdogTimeout` carry.
    pub task_id: TaskId,
    /// The task's priority; 0 is the highest.
    pub priority: u16,
    /// Whether the task is cyclic, event-triggered or freewheeling.
    pub kind: TaskType,
    /// The cycle interval; zero for a task that is not cyclic.
    pub interval: Duration,
    /// The watchdog timeout; zero when the task has none.
    pub watchdog: Duration,
    /// Whether the task table marks the task enabled at start. Only
    /// [`run_round`](VmRunning::run_round) heeds it.
    pub enabled: bool,
}

/// How a task has run so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskStatus {
    /// Completed scans of the task, by either `run_round` or `run_task`.
    pub scan_count: u64,
    /// The execution time of the last completed scan, as the host's
    /// [`Clock`] measured it.
    pub last_execute: Duration,
    /// The longest execution time of any completed scan.
    pub max_execute: Duration,
    /// The times `run_round`'s scheduler found the task's next cycle already
    /// past when it ran.
    pub overrun_count: u64,
    /// The uptime at which `run_round` next finds a cyclic task due; `None`
    /// for a task that is not cyclic.
    pub next_due: Option<Duration>,
}

/// Why [`VmRunning::run_task`] did not complete.
#[derive(Debug)]
pub enum RunTaskError {
    /// The index is not a position in the task table. Nothing ran and
    /// nothing changed.
    NoSuchTask(usize),
    /// A debug round is paused mid-scan. Nothing ran and nothing changed.
    Paused,
    /// The task trapped. Pass the context to
    /// [`VmRunning::fault`] to transition to the faulted state.
    Fault(FaultContext),
}

impl fmt::Display for RunTaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunTaskError::NoSuchTask(index) => write!(f, "no task at index {index}"),
            RunTaskError::Paused => write!(f, "a debug round is paused mid-scan"),
            RunTaskError::Fault(ctx) => write!(
                f,
                "task {} instance {} trapped: {}",
                ctx.task_id, ctx.instance_id, ctx.trap
            ),
        }
    }
}

/// The name `container` records for the task at `index`. The first entry
/// for an index wins; an entry for an index past the task table names no
/// task.
fn task_name(container: &Container, index: usize) -> Option<&str> {
    container
        .debug_section
        .as_ref()?
        .task_names
        .iter()
        .find(|entry| usize::from(entry.task_index) == index)
        .map(|entry| entry.name.as_str())
}

/// The description of every task in `task_states`, in task-table order.
/// The names borrow from the container, not from `task_states`, so a
/// listing outlives the VM state it was read from.
fn task_infos<'a: 's, 's>(
    container: &'a Container,
    task_states: &'s [TaskState],
) -> impl Iterator<Item = TaskInfo<'a>> + 's {
    task_states.iter().enumerate().map(|(index, t)| TaskInfo {
        index,
        name: task_name(container, index),
        task_id: t.task_id,
        priority: t.priority,
        kind: t.task_type,
        interval: Duration::from_micros(t.interval_us),
        watchdog: Duration::from_micros(t.watchdog_us),
        enabled: t.enabled,
    })
}

impl<'a> VmReady<'a> {
    /// The loaded program's tasks, in task-table order.
    pub fn tasks(&self) -> impl Iterator<Item = TaskInfo<'a>> + '_ {
        task_infos(self.container, self.task_states)
    }
}

impl<'a> VmRunning<'a> {
    /// The loaded program's tasks, in task-table order.
    pub fn tasks(&self) -> impl Iterator<Item = TaskInfo<'a>> + '_ {
        task_infos(self.container, self.task_states)
    }

    /// How the task at `index` has run so far, or `None` when `index` is not
    /// a position in the task table.
    pub fn task_status(&self, index: usize) -> Option<TaskStatus> {
        let t = self.task_states.get(index)?;
        Some(TaskStatus {
            scan_count: t.scan_count,
            last_execute: Duration::from_micros(t.last_execute_us),
            max_execute: Duration::from_micros(t.max_execute_us),
            overrun_count: t.overrun_count,
            next_due: (t.task_type == TaskType::Cyclic)
                .then(|| Duration::from_micros(t.next_due_us)),
        })
    }

    /// Runs the task at `index` exactly once, at `uptime`, whether or not
    /// [`run_round`](Self::run_round) would find it due, and whether or not
    /// the task table marks it enabled.
    ///
    /// The call is a scheduling round that holds only this task, with the
    /// same phases as a round of `run_round`: it records `uptime` (and
    /// writes the uptime system variables when the container declares them),
    /// runs each of the task's program instances once in declaration order,
    /// times them with `clock` for the watchdog and the task's statistics,
    /// and counts the round in [`scan_count`](Self::scan_count). Like
    /// `run_round`, it counts whole microseconds, truncating `uptime` and
    /// taking a time past `u64::MAX` microseconds as `u64::MAX` microseconds,
    /// and it moves [`time`](Self::time) forward to `uptime`, never back.
    ///
    /// A cyclic task's next cycle restarts one interval after `uptime`,
    /// so `run_round` does not run it again before then. No overrun is
    /// counted.
    ///
    /// # Errors
    ///
    /// - [`RunTaskError::NoSuchTask`] when `index` is not a position in the
    ///   task table, and [`RunTaskError::Paused`] while a debug round is
    ///   paused mid-scan. Either leaves the VM exactly as it was.
    /// - [`RunTaskError::Fault`] when an instance traps or the watchdog
    ///   fires. The VM should then transition with [`fault`](Self::fault).
    pub fn run_task<C: Clock>(
        &mut self,
        index: usize,
        uptime: Duration,
        clock: &mut C,
    ) -> Result<(), RunTaskError> {
        if matches!(self.phase, Phase::PausedAt(_)) {
            return Err(RunTaskError::Paused);
        }
        if index >= self.task_states.len() {
            return Err(RunTaskError::NoSuchTask(index));
        }

        let uptime_us = whole_micros(uptime);
        self.time_us = self.time_us.max(uptime_us);
        self.set_uptime(uptime_us);

        // Stub: INPUT_FREEZE (no-op), as in `run_round`.

        self.execute_task(index, uptime_us, clock)
            .map_err(RunTaskError::Fault)?;
        TaskScheduler::new(self.task_states).restart_cycle(index, uptime_us);

        // Stub: OUTPUT_FLUSH (no-op), as in `run_round`.

        self.scan_count = self.scan_count.saturating_add(1);
        Ok(())
    }
}
