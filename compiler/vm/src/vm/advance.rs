//! Advancing a running VM to a time the host gives
//! (`specs/design/vm-advance-to.md`).
//!
//! [`VmRunning::advance_to`] runs one scheduling round at each instant a
//! cyclic task falls due on the way to the host's time, reusing
//! [`VmRunning::run_round`] for each, so a round under `advance_to` is exactly
//! a round a host would have run by hand.

use core::time::Duration;

use ironplc_container::{TaskId, TaskType};

use super::{FaultContext, VmRunning};
use crate::clock::Clock;

/// How an [`advance_to`](VmRunning::advance_to) call that did not fail ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvanceOutcome {
    /// The VM reached the requested time, running `rounds` rounds on the way.
    Reached { rounds: u64 },
    /// A stop had been requested; nothing ran and the time did not move.
    StopRequested,
}

/// Why an [`advance_to`](VmRunning::advance_to) call failed.
#[derive(Debug)]
pub enum AdvanceError {
    /// The requested time is earlier than the time already reached. Nothing
    /// ran and the time did not move.
    TimeBeforeReached {
        reached: Duration,
        requested: Duration,
    },
    /// The task is enabled but due at every instant — freewheeling, or cyclic
    /// with a zero interval — so it has no times to run at. Nothing ran and
    /// the time did not move. Apply a rate first with
    /// [`resolve_cycle_time`](crate::freewheeling::resolve_cycle_time).
    NoCycleTime(TaskId),
    /// The round at `at` trapped after `rounds` rounds completed. The time
    /// stays at `at`; transition with [`VmRunning::fault`].
    Fault {
        context: FaultContext,
        at: Duration,
        rounds: u64,
    },
}

impl<'a> VmRunning<'a> {
    /// Advances the VM from [`time`](Self::time) to `t`, running a round at
    /// each instant in `[time, t)` at which an enabled cyclic task falls due,
    /// in time order, and leaves the time at `t`.
    ///
    /// The scheduler counts whole microseconds, so `t` is truncated to a whole
    /// microsecond, and a `t` past `u64::MAX` microseconds is taken as
    /// `u64::MAX` microseconds.
    ///
    /// A task due exactly at `t` does not run here: it runs in the advance
    /// that starts at `t`, so inputs the host writes at `t` reach it.
    /// `clock` times each task for the watchdog, as in
    /// [`run_round`](Self::run_round); it does not move the time.
    pub fn advance_to<C: Clock>(
        &mut self,
        t: Duration,
        clock: &mut C,
    ) -> Result<AdvanceOutcome, AdvanceError> {
        let t_us = whole_micros(t);
        if self.stop_requested {
            return Ok(AdvanceOutcome::StopRequested);
        }
        if t_us < self.time_us {
            return Err(AdvanceError::TimeBeforeReached {
                reached: Duration::from_micros(self.time_us),
                requested: Duration::from_micros(t_us),
            });
        }
        if let Some(task_id) = self.first_task_without_cycle_time() {
            return Err(AdvanceError::NoCycleTime(task_id));
        }

        let mut rounds = 0u64;
        while let Some(due_us) = self.next_due_us() {
            if due_us >= t_us {
                break;
            }
            // A task that fell due before the time reached (the debug driver
            // moves time without scheduling) runs now, not in the past.
            let at_us = due_us.max(self.time_us);
            self.run_round(at_us, clock)
                .map_err(|context| AdvanceError::Fault {
                    context,
                    at: Duration::from_micros(at_us),
                    rounds,
                })?;
            rounds = rounds.saturating_add(1);
        }

        self.time_us = t_us;
        Ok(AdvanceOutcome::Reached { rounds })
    }

    /// The first enabled task, in task-table order, that is due at every
    /// instant and so cannot be scheduled on a timeline.
    ///
    /// Checking this up front is also what makes `advance_to` terminate:
    /// every other enabled cyclic task moves its due time forward by a
    /// non-zero interval each time it runs.
    fn first_task_without_cycle_time(&self) -> Option<TaskId> {
        self.task_states
            .iter()
            .find(|t| {
                t.enabled
                    && match t.task_type {
                        TaskType::Freewheeling => true,
                        TaskType::Cyclic => t.interval_us == 0,
                        TaskType::Event => false,
                    }
            })
            .map(|t| t.task_id)
    }
}

/// `t` in the whole microseconds the scheduler counts, truncating a fraction
/// and saturating at `u64::MAX`.
fn whole_micros(t: Duration) -> u64 {
    u64::try_from(t.as_micros()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use ironplc_container::{
        opcode, Container, ContainerBuilder, FunctionId, TaskEntry, TaskId, TaskType,
    };
    use spec_test_macro::spec_test;

    use super::{AdvanceError, AdvanceOutcome};
    use crate::error::Trap;
    use crate::test_support::{freewheeling_task, load_and_start, program_instance};
    use crate::{NoopDebugHook, Vm, VmBuffers};

    const LOG: ironplc_container::VarIndex = ironplc_container::VarIndex::new(0);

    fn cyclic_task(task_id: u16, priority: u16, interval_us: u64) -> TaskEntry {
        TaskEntry {
            task_type: TaskType::Cyclic,
            interval_us,
            ..freewheeling_task(task_id, priority, 0)
        }
    }

    /// `log := log * 10 + const[digit_index]`: each run appends one digit to
    /// the shared variable, so its value records which tasks ran in order.
    fn append_digit(digit_const: u8) -> [u8; 15] {
        #[rustfmt::skip]
        let bytecode = [
            opcode::LOAD_VAR_I32, 0, 0,
            opcode::LOAD_CONST_I32, 0, 0, // 10
            opcode::MUL_I32,
            opcode::LOAD_CONST_I32, digit_const, 0,
            opcode::ADD_I32,
            opcode::STORE_VAR_I32, 0, 0,
            opcode::RET_VOID,
        ];
        bytecode
    }

    /// A container whose tasks each append a digit to [`LOG`]: task `i`
    /// (from `tasks`) appends digit `i + 1`.
    fn logging_container(tasks: &[TaskEntry]) -> Container {
        let mut builder = ContainerBuilder::new()
            .num_variables(1)
            .shared_globals_size(1)
            .add_i32_constant(10)
            .add_function(FunctionId::new(0), &[opcode::RET_VOID], 0, 0, 0);
        for i in 0..tasks.len() {
            builder = builder.add_i32_constant(i as i32 + 1);
        }
        for (i, task) in tasks.iter().enumerate() {
            let function = i as u16 + 1;
            builder = builder
                .add_function(
                    FunctionId::new(function),
                    &append_digit(i as u8 + 1),
                    2,
                    0,
                    0,
                )
                .add_task(task.clone())
                .add_program_instance(program_instance(
                    i as u16,
                    task.task_id.raw(),
                    function,
                    1,
                    0,
                ));
        }
        builder.max_call_depth(1).build()
    }

    /// Task 0 (digit 1): priority 1, every 30 µs. Task 1 (digit 2):
    /// priority 0, every 20 µs. Both are first due at 0.
    fn two_task_container() -> Container {
        logging_container(&[cyclic_task(0, 1, 30), cyclic_task(1, 0, 20)])
    }

    fn one_task_container(interval_us: u64) -> Container {
        logging_container(&[cyclic_task(0, 0, interval_us)])
    }

    fn us(micros: u64) -> Duration {
        Duration::from_micros(micros)
    }

    fn reached(rounds: u64) -> AdvanceOutcome {
        AdvanceOutcome::Reached { rounds }
    }

    #[spec_test(REQ_AT_vm_001)]
    fn time_when_started_then_zero() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let vm = load_and_start(&c, &mut b).unwrap();

        assert_eq!(vm.time(), us(0));
    }

    #[spec_test(REQ_AT_vm_001)]
    fn time_when_resumed_then_zero() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let vm = Vm::new().load(&c, &mut b).unwrap().resume(7);

        assert_eq!(vm.time(), us(0));
    }

    #[spec_test(REQ_AT_vm_002)]
    fn time_when_run_round_then_moves_forward_only() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        vm.run_round(100).unwrap();
        assert_eq!(vm.time(), us(100));
        vm.run_round(50).unwrap();
        assert_eq!(vm.time(), us(100));
    }

    #[spec_test(REQ_AT_vm_002)]
    fn time_when_run_round_debug_then_moves_forward_only() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        vm.run_round_debug(200, &mut NoopDebugHook).unwrap();
        assert_eq!(vm.time(), us(200));
        vm.run_round_debug(150, &mut NoopDebugHook).unwrap();
        assert_eq!(vm.time(), us(200));
    }

    #[spec_test(REQ_AT_vm_010)]
    #[spec_test(REQ_AT_vm_011)]
    fn advance_to_when_two_tasks_then_rounds_at_each_due_time_in_order() {
        let c = two_task_container();
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        let outcome = vm.advance_to(us(61)).unwrap();

        // Rounds at 0 (task 1 then task 0: lower priority number first),
        // 20 (task 1), 30 (task 0), 40 (task 1) and 60 (task 1, task 0).
        assert_eq!(outcome, reached(5));
        assert_eq!(vm.read_variable(LOG).unwrap(), 2_121_221);
        assert_eq!(vm.uptime(), Duration::from_micros(60));
    }

    #[spec_test(REQ_AT_vm_011)]
    fn advance_to_when_equal_priorities_then_lower_task_id_first() {
        let c = logging_container(&[cyclic_task(0, 0, 10), cyclic_task(1, 0, 10)]);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        vm.advance_to(us(1)).unwrap();

        assert_eq!(vm.read_variable(LOG).unwrap(), 12);
    }

    #[spec_test(REQ_AT_vm_010)]
    fn advance_to_when_task_disabled_then_it_neither_runs_nor_refuses() {
        let disabled = TaskEntry {
            flags: 0,
            ..freewheeling_task(1, 0, 0)
        };
        let c = logging_container(&[cyclic_task(0, 0, 10), disabled]);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        assert_eq!(vm.advance_to(us(25)).unwrap(), reached(3));
        assert_eq!(vm.read_variable(LOG).unwrap(), 111);
    }

    #[spec_test(REQ_AT_vm_012)]
    fn advance_to_when_task_due_at_end_then_runs_in_next_advance() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        assert_eq!(vm.advance_to(us(10)).unwrap(), reached(1));
        assert_eq!(vm.scan_count(), 1);

        assert_eq!(vm.advance_to(us(11)).unwrap(), reached(1));
        assert_eq!(vm.uptime(), Duration::from_micros(10));
    }

    #[spec_test(REQ_AT_vm_013)]
    fn advance_to_when_task_overdue_then_runs_at_time_reached() {
        let c = one_task_container(20);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();
        // The debug driver runs a scan at 50 without scheduling the task,
        // which stays due at 0.
        vm.run_round_debug(50, &mut NoopDebugHook).unwrap();

        assert_eq!(vm.advance_to(us(51)).unwrap(), reached(1));

        assert_eq!(vm.uptime(), Duration::from_micros(50));
        assert_eq!(vm.next_due_us(), Some(70));
    }

    #[spec_test(REQ_AT_vm_014)]
    fn advance_to_when_task_exceeds_watchdog_then_watchdog_fault() {
        let task = TaskEntry {
            watchdog_us: 5,
            ..cyclic_task(0, 0, 10)
        };
        let c = logging_container(&[task]);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();
        vm.clock = crate::test_support::ManualClock::stepping(6);

        let err = vm.advance_to(us(100)).unwrap_err();

        match err {
            AdvanceError::Fault { context, .. } => {
                assert_eq!(context.trap, Trap::WatchdogTimeout(TaskId::new(0)));
            }
            other => panic!("expected a watchdog fault, got {other:?}"),
        }
    }

    #[spec_test(REQ_AT_vm_020)]
    fn advance_to_when_rounds_run_then_reports_count_and_reaches_t() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        assert_eq!(vm.advance_to(us(35)).unwrap(), reached(4));

        assert_eq!(vm.time(), us(35));
        assert_eq!(vm.scan_count(), 4);
    }

    #[spec_test(REQ_AT_vm_021)]
    fn advance_to_when_no_task_due_then_no_round_and_reaches_t() {
        let c = one_task_container(100);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();
        vm.advance_to(us(1)).unwrap();

        assert_eq!(vm.advance_to(us(99)).unwrap(), reached(0));

        assert_eq!(vm.time(), us(99));
        assert_eq!(vm.scan_count(), 1);
    }

    #[spec_test(REQ_AT_vm_021)]
    fn advance_to_when_no_enabled_task_then_no_round_and_reaches_t() {
        let disabled = TaskEntry {
            flags: 0,
            ..cyclic_task(0, 0, 10)
        };
        let c = logging_container(&[disabled]);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        assert_eq!(vm.advance_to(us(1_000)).unwrap(), reached(0));
        assert_eq!(vm.time(), us(1_000));
    }

    #[spec_test(REQ_AT_vm_022)]
    fn advance_to_when_t_is_time_reached_then_no_round() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();
        vm.advance_to(us(10)).unwrap();

        assert_eq!(vm.advance_to(us(10)).unwrap(), reached(0));

        assert_eq!(vm.scan_count(), 1);
        assert_eq!(vm.time(), us(10));
    }

    #[spec_test(REQ_AT_vm_023)]
    fn advance_to_when_split_then_same_result_as_one_call() {
        let c = two_task_container();

        let mut whole_bufs = VmBuffers::from_container(&c);
        let mut whole = load_and_start(&c, &mut whole_bufs).unwrap();
        whole.advance_to(us(95)).unwrap();

        let mut split_bufs = VmBuffers::from_container(&c);
        let mut split = load_and_start(&c, &mut split_bufs).unwrap();
        for t in [7, 20, 20, 41, 60, 95] {
            split.advance_to(us(t)).unwrap();
        }

        assert_eq!(
            split.read_variable(LOG).unwrap(),
            whole.read_variable(LOG).unwrap()
        );
        assert_eq!(split.scan_count(), whole.scan_count());
        assert_eq!(split.uptime(), whole.uptime());
        assert_eq!(split.time(), whole.time());
    }

    #[spec_test(REQ_AT_vm_030)]
    fn advance_to_when_t_before_time_reached_then_refuses_without_running() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();
        vm.advance_to(us(50)).unwrap();

        let err = vm.advance_to(us(40)).unwrap_err();

        assert!(matches!(
            err,
            AdvanceError::TimeBeforeReached { reached, requested }
                if reached == us(50) && requested == us(40)
        ));
        assert_eq!(vm.scan_count(), 5);
        assert_eq!(vm.time(), us(50));
    }

    #[spec_test(REQ_AT_vm_031)]
    fn advance_to_when_freewheeling_task_then_refuses_without_running() {
        let c = logging_container(&[cyclic_task(0, 0, 10), freewheeling_task(1, 0, 0)]);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        let err = vm.advance_to(us(100)).unwrap_err();

        assert!(matches!(err, AdvanceError::NoCycleTime(id) if id == TaskId::new(1)));
        assert_eq!(vm.scan_count(), 0);
        assert_eq!(vm.time(), us(0));
    }

    #[spec_test(REQ_AT_vm_031)]
    fn advance_to_when_cyclic_task_has_zero_interval_then_refuses() {
        let c = logging_container(&[cyclic_task(0, 0, 0)]);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        let err = vm.advance_to(us(100)).unwrap_err();

        assert!(matches!(err, AdvanceError::NoCycleTime(id) if id == TaskId::new(0)));
        assert_eq!(vm.scan_count(), 0);
    }

    /// One cyclic task, every 10 µs, that counts its runs in var 0 and then
    /// divides by `3 - count`, so its third run (at 20 µs) traps.
    fn third_run_traps_container() -> Container {
        #[rustfmt::skip]
        let scan = [
            opcode::LOAD_VAR_I32, 0, 0,
            opcode::LOAD_CONST_I32, 0, 0, // 1
            opcode::ADD_I32,
            opcode::STORE_VAR_I32, 0, 0,
            opcode::LOAD_CONST_I32, 1, 0, // 3
            opcode::LOAD_CONST_I32, 1, 0, // 3
            opcode::LOAD_VAR_I32, 0, 0,
            opcode::SUB_I32,
            opcode::DIV_I32,
            opcode::STORE_VAR_I32, 1, 0,
            opcode::RET_VOID,
        ];
        ContainerBuilder::new()
            .num_variables(2)
            .add_i32_constant(1)
            .add_i32_constant(3)
            .add_function(FunctionId::new(0), &[opcode::RET_VOID], 0, 2, 0)
            .add_function(FunctionId::new(1), &scan, 3, 2, 0)
            .add_task(cyclic_task(0, 0, 10))
            .add_program_instance(program_instance(0, 0, 1, 0, 2))
            .max_call_depth(1)
            .build()
    }

    #[spec_test(REQ_AT_vm_040)]
    #[spec_test(REQ_AT_vm_041)]
    fn advance_to_when_round_traps_then_stops_at_that_round() {
        let c = third_run_traps_container();
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        let err = vm.advance_to(us(100)).unwrap_err();

        match err {
            AdvanceError::Fault {
                context,
                at,
                rounds,
            } => {
                assert_eq!(context.trap, Trap::DivideByZero);
                assert_eq!(at, us(20));
                assert_eq!(rounds, 2);
            }
            other => panic!("expected a fault, got {other:?}"),
        }
        assert_eq!(vm.time(), us(20));
        assert_eq!(vm.read_variable(LOG).unwrap(), 3);
    }

    #[spec_test(REQ_AT_vm_050)]
    fn advance_to_when_stop_requested_then_runs_nothing() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();
        vm.advance_to(us(5)).unwrap();
        vm.request_stop();

        assert_eq!(
            vm.advance_to(us(100)).unwrap(),
            AdvanceOutcome::StopRequested
        );

        assert_eq!(vm.scan_count(), 1);
        assert_eq!(vm.time(), us(5));
    }

    #[spec_test(REQ_AT_vm_024)]
    fn advance_to_when_t_has_fraction_of_microsecond_then_truncates() {
        let c = one_task_container(10);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        // 10.999 µs truncates to 10 µs, where the second round is due and
        // so does not run.
        assert_eq!(
            vm.advance_to(Duration::from_nanos(10_999)).unwrap(),
            reached(1)
        );

        assert_eq!(vm.time(), us(10));
    }

    #[spec_test(REQ_AT_vm_025)]
    fn advance_to_when_t_past_u64_microseconds_then_saturates() {
        let disabled = TaskEntry {
            flags: 0,
            ..cyclic_task(0, 0, 10)
        };
        let c = logging_container(&[disabled]);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();

        assert_eq!(vm.advance_to(Duration::MAX).unwrap(), reached(0));

        assert_eq!(vm.time(), us(u64::MAX));
    }
}
