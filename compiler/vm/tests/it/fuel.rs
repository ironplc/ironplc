//! Conformance tests for fuel, the host's deterministic limit on how long a
//! program runs (`specs/design/vm-instruction-budget.md`).

use crate::common::{
    freewheeling_task, load_and_start, program_instance, single_function_container,
    steel_thread_container, timer_test_container, ManualClock, VmBuffers,
};
use core::time::Duration;
use ironplc_container::TaskType;
use ironplc_container::{
    opcode, Container, ContainerBuilder, FunctionId, InstanceId, TaskId, VarIndex,
};
use ironplc_vm::error::Trap;
use ironplc_vm::{AdvanceError, AdvanceOutcome, RunTaskError};
use ironplc_vm::{BreakpointTable, DebuggerHook, PauseReason, RoundOutcome, Slot, Vm};
use spec_test_macro::spec_test;

/// The offset of the `JMP` back to the loop head in [`COUNTDOWN`].
const COUNTDOWN_BACK_JUMP: usize = 20;

/// `WHILE var[0] > 0 DO var[0] := var[0] - 1 END_WHILE`, with `pool[0] = 0`
/// and `pool[1] = 1`.
///
/// Starting from `var[0] = n`, each pass takes the `JMP` back to the loop
/// head, and the last test takes the `JMP_IF_NOT` out of the loop: `n + 1`
/// units of fuel.
#[rustfmt::skip]
const COUNTDOWN: [u8; 24] = [
    opcode::LOAD_VAR_I32, 0x00, 0x00,   // 0: LOOP
    opcode::LOAD_CONST_I32, 0x00, 0x00, // 3
    opcode::GT_I32,                     // 6
    opcode::JMP_IF_NOT, 0x0D, 0x00,     // 7: -> END (23)
    opcode::LOAD_VAR_I32, 0x00, 0x00,   // 10
    opcode::LOAD_CONST_I32, 0x01, 0x00, // 13
    opcode::SUB_I32,                    // 16
    opcode::STORE_VAR_I32, 0x00, 0x00,  // 17
    opcode::JMP, 0xE9, 0xFF,            // 20: -> LOOP (0)
    opcode::RET_VOID,                   // 23: END
];

fn countdown_fuel(n: u64) -> u64 {
    n + 1
}

fn countdown_container() -> Container {
    single_function_container(&COUNTDOWN, 1, &[0, 1])
}

/// A started countdown VM with `var[0] = n`.
macro_rules! countdown_vm {
    ($c:ident, $b:ident, $n:expr) => {{
        $b.vars[0] = Slot::from_i32($n);
        load_and_start(&$c, &mut $b).unwrap()
    }};
}

/// `JMP +0`: a taken jump to the next instruction, which spends one unit and
/// changes nothing else.
const JMP_NEXT: [u8; 3] = [opcode::JMP, 0x00, 0x00];

/// Two freewheeling tasks, each with one program instance. Each instance's
/// scan takes one jump, then stores `pool[0]` (7) into its own variable: task
/// 0 into `var[0]`, task 1 into `var[1]`.
fn two_task_container() -> Container {
    #[rustfmt::skip]
    let first: [u8; 10] = [
        opcode::JMP, 0x00, 0x00,
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    #[rustfmt::skip]
    let second: [u8; 10] = [
        opcode::JMP, 0x00, 0x00,
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::STORE_VAR_I32, 0x01, 0x00,
        opcode::RET_VOID,
    ];
    ContainerBuilder::new()
        .num_variables(2)
        .add_i32_constant(7)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 2, 0)
        .add_function(FunctionId::new(1), &first, 2, 2, 0)
        .add_function(FunctionId::new(2), &second, 2, 2, 0)
        .add_task(freewheeling_task(0, 0, 0))
        .add_task(freewheeling_task(1, 1, 0))
        .add_program_instance(program_instance(0, 0, 1, 0, 1))
        .add_program_instance(program_instance(1, 1, 2, 1, 1))
        .max_call_depth(1)
        .build()
}

/// A scan that stores `pool[0]` (5) into `var[0]`, then calls function 2
/// with `pool[1]` (9) and stores what it returns into `var[1]`. Function 2
/// returns its parameter, which it receives in `var[2]`.
fn call_container() -> Container {
    #[rustfmt::skip]
    let scan: [u8; 18] = [
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::LOAD_CONST_I32, 0x01, 0x00,
        opcode::CALL, 0x02, 0x00, 0x02, 0x00,
        opcode::STORE_VAR_I32, 0x01, 0x00,
        opcode::RET_VOID,
    ];
    #[rustfmt::skip]
    let callee: [u8; 4] = [
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::RET,
    ];
    ContainerBuilder::new()
        .num_variables(3)
        .add_i32_constant(5)
        .add_i32_constant(9)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 3, 0)
        .add_function(FunctionId::SCAN, &scan, 4, 3, 0)
        .add_function(FunctionId::new(2), &callee, 4, 1, 1)
        .init_function_id(FunctionId::INIT)
        .entry_function_id(FunctionId::SCAN)
        .max_call_depth(2)
        .build()
}

#[spec_test(REQ_FU_vm_001)]
fn fuel_when_not_set_then_none_and_never_traps() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = countdown_vm!(c, b, 100_000);

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.fuel(), None);
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 0);
}

#[spec_test(REQ_FU_vm_002)]
fn fuel_when_spanning_rounds_then_spent_by_each_round() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = countdown_vm!(c, b, 3);
    // The first round counts down from 3; the next two find var[0] = 0.
    vm.set_fuel(Some(countdown_fuel(3) + 2 * countdown_fuel(0)));

    for _ in 0..3 {
        vm.run_round(Duration::ZERO).unwrap();
    }
    assert_eq!(vm.fuel(), Some(0));

    let fault = vm.run_round(Duration::ZERO).unwrap_err();
    assert_eq!(fault.trap, Trap::OutOfFuel);
}

#[spec_test(REQ_FU_vm_003)]
fn fuel_when_two_tasks_then_both_spend_one_total() {
    let c = two_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(10));

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 7);
    assert_eq!(vm.read_variable(VarIndex::new(1)).unwrap(), 7);
    assert_eq!(vm.fuel(), Some(8));
}

/// A steel-thread container whose init function takes one jump.
fn jumping_init_container() -> Container {
    let mut init = JMP_NEXT.to_vec();
    init.push(opcode::RET_VOID);
    ContainerBuilder::new()
        .num_variables(1)
        .add_function(FunctionId::INIT, &init, 0, 1, 0)
        .add_function(FunctionId::SCAN, &JMP_NEXT, 0, 1, 0)
        .init_function_id(FunctionId::INIT)
        .entry_function_id(FunctionId::SCAN)
        .max_call_depth(1)
        .build()
}

#[spec_test(REQ_FU_vm_004)]
fn fuel_when_set_before_start_then_init_spends_and_rest_carries() {
    let c = jumping_init_container();
    let mut b = VmBuffers::from_container(&c);
    let mut ready = Vm::new().load(&c, &mut b).unwrap();
    ready.set_fuel(Some(10));

    let mut vm = ready.start().unwrap();
    assert_eq!(vm.fuel(), Some(9));

    vm.run_round(Duration::ZERO, &mut ManualClock::default())
        .unwrap();
    assert_eq!(vm.fuel(), Some(8));
}

#[spec_test(REQ_FU_vm_004)]
fn fuel_when_init_needs_more_than_set_then_start_traps() {
    let c = jumping_init_container();
    let mut b = VmBuffers::from_container(&c);
    let mut ready = Vm::new().load(&c, &mut b).unwrap();
    ready.set_fuel(Some(0));

    let fault = ready.start().err().unwrap();

    assert_eq!(fault.trap, Trap::OutOfFuel);
}

#[spec_test(REQ_FU_vm_005)]
fn fuel_when_debug_pause_before_jump_then_jump_spends_once_on_resume() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = countdown_vm!(c, b, 1);
    let mut table = BreakpointTable::new();
    let id = table.add(FunctionId::SCAN, COUNTDOWN_BACK_JUMP);
    let mut hook = DebuggerHook::new(&table);
    vm.set_fuel(Some(countdown_fuel(1)));

    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Paused(PauseReason::Breakpoint(id)));
    assert_eq!(vm.fuel(), Some(countdown_fuel(1)));

    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Completed);
    assert_eq!(vm.fuel(), Some(0));
}

#[spec_test(REQ_FU_vm_005)]
fn fuel_when_debug_pause_before_jump_with_none_left_then_resume_traps() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = countdown_vm!(c, b, 1);
    let mut table = BreakpointTable::new();
    let id = table.add(FunctionId::SCAN, COUNTDOWN_BACK_JUMP);
    let mut hook = DebuggerHook::new(&table);
    vm.set_fuel(Some(0));

    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Paused(PauseReason::Breakpoint(id)));

    let fault = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap_err();
    assert_eq!(fault.trap, Trap::OutOfFuel);
}

/// One enabled cyclic task every millisecond, whose scan takes one jump.
fn cyclic_jump_container() -> Container {
    let mut task = freewheeling_task(0, 0, 0);
    task.task_type = TaskType::Cyclic;
    task.interval_us = 1_000;
    ContainerBuilder::new()
        .num_variables(1)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 1, 0)
        .add_function(FunctionId::SCAN, &JMP_NEXT, 0, 1, 0)
        .add_task(task)
        .add_program_instance(program_instance(0, 0, 1, 0, 1))
        .max_call_depth(1)
        .build()
}

#[spec_test(REQ_FU_vm_006)]
fn fuel_when_advance_to_then_each_round_spends() {
    let c = cyclic_jump_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(10));

    // Rounds at 0, 1, 2, 3 and 4 ms; the task due at 5 ms runs in the next
    // advance.
    let outcome = vm.advance_to(Duration::from_millis(5)).unwrap();

    assert_eq!(outcome, AdvanceOutcome::Reached { rounds: 5 });
    assert_eq!(vm.fuel(), Some(5));
}

#[spec_test(REQ_FU_vm_006)]
fn fuel_when_advance_to_runs_out_then_fault() {
    let c = cyclic_jump_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(2));

    let err = vm.advance_to(Duration::from_millis(5)).unwrap_err();

    match err {
        AdvanceError::Fault {
            context, rounds, ..
        } => {
            assert_eq!(context.trap, Trap::OutOfFuel);
            assert_eq!(rounds, 2);
        }
        other => panic!("expected a fault, got {other:?}"),
    }
}

#[spec_test(REQ_FU_vm_006)]
fn fuel_when_run_task_then_spends_from_same_fuel() {
    let c = cyclic_jump_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(1));

    vm.run_task(0, Duration::ZERO).unwrap();
    assert_eq!(vm.fuel(), Some(0));

    match vm.run_task(0, Duration::ZERO).unwrap_err() {
        RunTaskError::Fault(context) => assert_eq!(context.trap, Trap::OutOfFuel),
        other => panic!("expected a fault, got {other:?}"),
    }
}

#[spec_test(REQ_FU_vm_010)]
fn fuel_when_loop_takes_jumps_then_one_unit_per_taken_jump() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = countdown_vm!(c, b, 3);
    vm.set_fuel(Some(100));

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.fuel(), Some(100 - countdown_fuel(3)));
}

/// `CMP_BR_I32 GT_S var[0] pool[0] +0`, then `RET_VOID`; `pool[0] = 0`.
#[rustfmt::skip]
const CMP_BR_GT_ZERO: [u8; 9] = [
    opcode::CMP_BR_I32, opcode::cmp_op::GT_S, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    opcode::RET_VOID,
];

#[spec_test(REQ_FU_vm_010)]
fn fuel_when_cmp_br_taken_then_spends_one_unit() {
    let c = single_function_container(&CMP_BR_GT_ZERO, 1, &[0]);
    let mut b = VmBuffers::from_container(&c);
    b.vars[0] = Slot::from_i32(5);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(10));

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.fuel(), Some(9));
}

#[spec_test(REQ_FU_vm_011)]
fn fuel_when_call_then_spends_one_unit() {
    let c = call_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(10));

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(1)).unwrap(), 9);
    assert_eq!(vm.fuel(), Some(9));
}

#[spec_test(REQ_FU_vm_011)]
fn fuel_when_fb_call_then_spends_one_unit() {
    let c = timer_test_container(5000, opcode::fb_type::TON);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(10));

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.fuel(), Some(9));
}

#[spec_test(REQ_FU_vm_012)]
fn fuel_when_straight_line_program_then_spends_nothing() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(0));

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(1)).unwrap(), 42);
    assert_eq!(vm.fuel(), Some(0));
}

#[spec_test(REQ_FU_vm_012)]
fn fuel_when_conditional_jump_not_taken_then_spends_nothing() {
    let c = single_function_container(&CMP_BR_GT_ZERO, 1, &[0]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(0));

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.fuel(), Some(0));
}

#[spec_test(REQ_FU_vm_020)]
fn fuel_when_round_needs_exactly_what_is_set_then_completes_with_zero() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = countdown_vm!(c, b, 3);
    vm.set_fuel(Some(countdown_fuel(3)));

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 0);
    assert_eq!(vm.fuel(), Some(0));
}

#[spec_test(REQ_FU_vm_021)]
fn fuel_when_call_finds_none_left_then_traps_and_callee_does_not_run() {
    let c = call_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(0));

    let fault = vm.run_round(Duration::ZERO).unwrap_err();
    assert_eq!(fault.trap, Trap::OutOfFuel);

    let faulted = vm.fault(fault);
    // The store before the call ran; the call and the store of its result
    // did not.
    assert_eq!(faulted.read_variable(VarIndex::new(0)).unwrap(), 5);
    assert_eq!(faulted.read_variable(VarIndex::new(1)).unwrap(), 0);
}

#[spec_test(REQ_FU_vm_022)]
fn fuel_when_out_in_second_task_then_fault_names_it() {
    let c = two_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(1));

    let fault = vm.run_round(Duration::ZERO).unwrap_err();

    assert_eq!(fault.trap, Trap::OutOfFuel);
    assert_eq!(fault.task_id, TaskId::new(1));
    assert_eq!(fault.instance_id, InstanceId::new(1));
}

#[spec_test(REQ_FU_vm_030)]
fn set_fuel_when_set_again_then_replaces_remainder() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = countdown_vm!(c, b, 3);
    vm.set_fuel(Some(1));
    vm.set_fuel(Some(50));
    assert_eq!(vm.fuel(), Some(50));

    vm.run_round(Duration::ZERO).unwrap();

    assert_eq!(vm.fuel(), Some(50 - countdown_fuel(3)));
}

#[spec_test(REQ_FU_vm_031)]
fn set_fuel_when_none_then_runs_without_limit() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = countdown_vm!(c, b, 3);
    vm.set_fuel(Some(0));
    vm.set_fuel(None);

    for _ in 0..10 {
        vm.run_round(Duration::ZERO).unwrap();
    }

    assert_eq!(vm.fuel(), None);
}

#[spec_test(REQ_FU_vm_032)]
fn fuel_when_faulted_then_reports_remainder_at_trap() {
    // A jump, then a division by pool[0] = 0, which traps.
    #[rustfmt::skip]
    let scan: [u8; 11] = [
        opcode::JMP, 0x00, 0x00,
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::DIV_I32,
        opcode::RET_VOID,
    ];
    let c = single_function_container(&scan, 1, &[0]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_fuel(Some(10));

    let fault = vm.run_round(Duration::ZERO).unwrap_err();
    assert_eq!(fault.trap, Trap::DivideByZero);
    let faulted = vm.fault(fault);

    assert_eq!(faulted.fuel(), Some(9));
}

#[spec_test(REQ_FU_vm_032)]
fn fuel_when_stopped_then_reports_remainder() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = countdown_vm!(c, b, 3);
    vm.set_fuel(Some(100));
    vm.run_round(Duration::ZERO).unwrap();

    let stopped = vm.stop();

    assert_eq!(stopped.fuel(), Some(100 - countdown_fuel(3)));
}

#[spec_test(REQ_FU_vm_040)]
fn fuel_when_clocks_differ_then_same_remainder() {
    let remainder_with = |clock: ManualClock| {
        let c = countdown_container();
        let mut b = VmBuffers::from_container(&c);
        let mut vm = countdown_vm!(c, b, 50);
        vm.clock = clock;
        vm.set_fuel(Some(1_000));
        for round in 0..3 {
            vm.run_round(Duration::from_millis(round)).unwrap();
        }
        vm.fuel()
    };

    let fast = remainder_with(ManualClock::stepping(0));
    let slow = remainder_with(ManualClock::stepping(1_000_000));

    assert_eq!(fast, slow);
    assert_eq!(
        fast,
        Some(1_000 - countdown_fuel(50) - 2 * countdown_fuel(0))
    );
}

/// A one-task container whose scan function is `scan` and whose task has the
/// given watchdog limit.
fn watchdog_container(scan: &[u8], watchdog_us: u64) -> Container {
    ContainerBuilder::new()
        .num_variables(1)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 1, 0)
        .add_function(FunctionId::SCAN, scan, 0, 1, 0)
        .add_task(freewheeling_task(0, 0, watchdog_us))
        .add_program_instance(program_instance(0, 0, 1, 0, 1))
        .max_call_depth(1)
        .build()
}

#[spec_test(REQ_FU_vm_041)]
fn fuel_when_task_within_limit_overruns_watchdog_then_watchdog_traps() {
    let c = watchdog_container(&JMP_NEXT, 100);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.clock = ManualClock::stepping(101);
    vm.set_fuel(Some(10));

    let fault = vm.run_round(Duration::ZERO).unwrap_err();

    assert_eq!(fault.trap, Trap::WatchdogTimeout(TaskId::new(0)));
    assert_eq!(vm.fuel(), Some(9));
}

#[spec_test(REQ_FU_vm_041)]
fn fuel_when_out_in_task_that_overruns_watchdog_then_fuel_traps() {
    let c = watchdog_container(&JMP_NEXT, 100);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.clock = ManualClock::stepping(101);
    vm.set_fuel(Some(0));

    let fault = vm.run_round(Duration::ZERO).unwrap_err();

    assert_eq!(fault.trap, Trap::OutOfFuel);
}
