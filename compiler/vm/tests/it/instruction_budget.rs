//! Conformance tests for the instruction budget
//! (`specs/design/vm-instruction-budget.md`).

use crate::common::{
    freewheeling_task, load_and_start, program_instance, single_function_container,
    steel_thread_container, ManualClock, VmBuffers,
};
use ironplc_container::VarIndex;
use ironplc_container::{opcode, Container, ContainerBuilder, FunctionId, InstanceId, TaskId};
use ironplc_vm::error::Trap;
use ironplc_vm::{BreakpointTable, DebuggerHook, PauseReason, RoundOutcome, Vm};
use spec_test_macro::spec_test;

/// Instructions the steel-thread scan executes: `LOAD_CONST STORE_VAR
/// LOAD_VAR LOAD_CONST ADD STORE_VAR RET_VOID`.
const STEEL_THREAD_INSTRUCTIONS: u64 = 7;

/// `WHILE var[0] > 0 DO var[0] := var[0] - 1 END_WHILE`, with `pool[0] = 0`
/// and `pool[1] = 1`.
///
/// Starting from `var[0] = n`, it executes 9 instructions per pass, then 4
/// for the test that ends the loop and 1 for `RET_VOID`: `9n + 5`.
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

fn countdown_instructions(n: u64) -> u64 {
    9 * n + 5
}

fn countdown_container() -> Container {
    single_function_container(&COUNTDOWN, 1, &[0, 1])
}

/// Two freewheeling tasks, each with one program instance. Each instance's
/// scan stores `pool[0]` (7) into its own variable: task 0 into `var[0]`,
/// task 1 into `var[1]`. Each scan executes 3 instructions.
fn two_task_container() -> Container {
    #[rustfmt::skip]
    let first: [u8; 7] = [
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    #[rustfmt::skip]
    let second: [u8; 7] = [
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

const TWO_TASK_INSTRUCTIONS: u64 = 6;

#[spec_test(REQ_IB_vm_001)]
fn instruction_budget_when_not_set_then_none_and_never_traps() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    b.vars[0] = ironplc_vm::Slot::from_i32(100_000);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_round(0).unwrap();

    assert_eq!(vm.instruction_budget(), None);
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 0);
}

#[spec_test(REQ_IB_vm_002)]
fn instruction_budget_when_spanning_rounds_then_spent_by_each_round() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(3 * STEEL_THREAD_INSTRUCTIONS));

    for _ in 0..3 {
        vm.run_round(0).unwrap();
    }
    assert_eq!(vm.instruction_budget(), Some(0));

    let fault = vm.run_round(0).unwrap_err();
    assert_eq!(fault.trap, Trap::InstructionBudgetExhausted);
}

#[spec_test(REQ_IB_vm_003)]
fn instruction_budget_when_two_tasks_then_both_spend_one_total() {
    let c = two_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(TWO_TASK_INSTRUCTIONS + 4));

    vm.run_round(0).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 7);
    assert_eq!(vm.read_variable(VarIndex::new(1)).unwrap(), 7);
    assert_eq!(vm.instruction_budget(), Some(4));
}

#[spec_test(REQ_IB_vm_004)]
fn instruction_budget_when_set_before_start_then_init_spends_and_rest_carries() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut ready = Vm::new().load(&c, &mut b).unwrap();
    ready.set_instruction_budget(Some(10));

    let mut vm = ready.start().unwrap();
    // The init function is a single `RET_VOID`.
    assert_eq!(vm.instruction_budget(), Some(9));

    vm.run_round(0, &mut ManualClock::default()).unwrap();
    assert_eq!(vm.instruction_budget(), Some(9 - STEEL_THREAD_INSTRUCTIONS));
}

#[spec_test(REQ_IB_vm_004)]
fn instruction_budget_when_init_exceeds_budget_then_start_traps() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut ready = Vm::new().load(&c, &mut b).unwrap();
    ready.set_instruction_budget(Some(0));

    let fault = ready.start().err().unwrap();

    assert_eq!(fault.trap, Trap::InstructionBudgetExhausted);
}

#[spec_test(REQ_IB_vm_005)]
fn instruction_budget_when_debug_pause_then_paused_instruction_spent_once_on_resume() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    // Offset 6 is the third instruction, so two execute before the pause.
    let mut table = BreakpointTable::new();
    let id = table.add(FunctionId::SCAN, 6);
    let mut hook = DebuggerHook::new(&table);
    vm.set_instruction_budget(Some(STEEL_THREAD_INSTRUCTIONS));

    let outcome = vm.run_round_debug(0, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Paused(PauseReason::Breakpoint(id)));
    assert_eq!(vm.instruction_budget(), Some(STEEL_THREAD_INSTRUCTIONS - 2));

    let outcome = vm.run_round_debug(0, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Completed);
    assert_eq!(vm.instruction_budget(), Some(0));
}

#[spec_test(REQ_IB_vm_005)]
fn instruction_budget_when_debug_pause_on_last_unit_then_pauses_and_resume_traps() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    let mut table = BreakpointTable::new();
    let id = table.add(FunctionId::SCAN, 6);
    let mut hook = DebuggerHook::new(&table);
    vm.set_instruction_budget(Some(2));

    let outcome = vm.run_round_debug(0, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Paused(PauseReason::Breakpoint(id)));

    let fault = vm.run_round_debug(0, &mut hook).unwrap_err();
    assert_eq!(fault.trap, Trap::InstructionBudgetExhausted);
}

#[spec_test(REQ_IB_vm_010)]
fn instruction_budget_when_loop_with_jumps_then_one_unit_per_instruction() {
    let c = countdown_container();
    let mut b = VmBuffers::from_container(&c);
    b.vars[0] = ironplc_vm::Slot::from_i32(3);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(1000));

    vm.run_round(0).unwrap();

    assert_eq!(
        vm.instruction_budget(),
        Some(1000 - countdown_instructions(3))
    );
}

#[spec_test(REQ_IB_vm_010)]
fn instruction_budget_when_call_and_ret_then_each_spends_one_unit() {
    // Callee (function 2, one parameter at var[2]): doubles its argument.
    #[rustfmt::skip]
    let callee: [u8; 8] = [
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::ADD_I32,
        opcode::RET,
    ];
    // Scan: push 21, call function 2, store the result to var[0].
    #[rustfmt::skip]
    let scan: [u8; 12] = [
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::CALL, 0x02, 0x00, 0x02, 0x00,
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    let c = ContainerBuilder::new()
        .num_variables(3)
        .add_i32_constant(21)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 3, 0)
        .add_function(FunctionId::SCAN, &scan, 16, 3, 0)
        .add_function(FunctionId::new(2), &callee, 4, 1, 1)
        .init_function_id(FunctionId::INIT)
        .entry_function_id(FunctionId::SCAN)
        .max_call_depth(2)
        .build();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(100));

    vm.run_round(0).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 42);
    // Four in the scan (LOAD_CONST CALL STORE_VAR RET_VOID) and four in the
    // callee (LOAD_VAR LOAD_VAR ADD RET).
    assert_eq!(vm.instruction_budget(), Some(100 - 8));
}

#[spec_test(REQ_IB_vm_011)]
fn instruction_budget_when_body_ends_without_ret_then_return_is_free() {
    #[rustfmt::skip]
    let scan: [u8; 6] = [
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::STORE_VAR_I32, 0x00, 0x00,
    ];
    let c = single_function_container(&scan, 1, &[5]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(2));

    vm.run_round(0).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 5);
    assert_eq!(vm.instruction_budget(), Some(0));
}

#[spec_test(REQ_IB_vm_020)]
fn instruction_budget_when_round_needs_exactly_budget_then_completes_with_zero() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(STEEL_THREAD_INSTRUCTIONS));

    vm.run_round(0).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(1)).unwrap(), 42);
    assert_eq!(vm.instruction_budget(), Some(0));
}

#[spec_test(REQ_IB_vm_021)]
fn instruction_budget_when_round_needs_more_then_traps_before_next_instruction() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    // Five instructions run: x := 10, then x + 32 is computed. The sixth,
    // the store to y, does not.
    vm.set_instruction_budget(Some(5));

    let fault = vm.run_round(0).unwrap_err();
    assert_eq!(fault.trap, Trap::InstructionBudgetExhausted);

    let faulted = vm.fault(fault);
    assert_eq!(faulted.read_variable(VarIndex::new(0)).unwrap(), 10);
    assert_eq!(faulted.read_variable(VarIndex::new(1)).unwrap(), 0);
}

#[spec_test(REQ_IB_vm_022)]
fn instruction_budget_when_exhausted_in_second_task_then_fault_names_it() {
    let c = two_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(TWO_TASK_INSTRUCTIONS - 1));

    let fault = vm.run_round(0).unwrap_err();

    assert_eq!(fault.trap, Trap::InstructionBudgetExhausted);
    assert_eq!(fault.task_id, TaskId::new(1));
    assert_eq!(fault.instance_id, InstanceId::new(1));
}

#[spec_test(REQ_IB_vm_030)]
fn set_instruction_budget_when_set_again_then_replaces_remainder() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(5));
    vm.set_instruction_budget(Some(50));
    assert_eq!(vm.instruction_budget(), Some(50));

    vm.run_round(0).unwrap();

    assert_eq!(
        vm.instruction_budget(),
        Some(50 - STEEL_THREAD_INSTRUCTIONS)
    );
}

#[spec_test(REQ_IB_vm_031)]
fn set_instruction_budget_when_none_then_runs_without_limit() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(1));
    vm.set_instruction_budget(None);

    for _ in 0..10 {
        vm.run_round(0).unwrap();
    }

    assert_eq!(vm.instruction_budget(), None);
}

#[spec_test(REQ_IB_vm_032)]
fn instruction_budget_when_faulted_then_reports_remainder_at_trap() {
    // pool[0] = 0, so the division traps after two instructions.
    #[rustfmt::skip]
    let scan: [u8; 8] = [
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::DIV_I32,
        opcode::RET_VOID,
    ];
    let c = single_function_container(&scan, 1, &[0]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(10));

    let fault = vm.run_round(0).unwrap_err();
    assert_eq!(fault.trap, Trap::DivideByZero);
    let faulted = vm.fault(fault);

    // LOAD_CONST, LOAD_CONST and the DIV_I32 that trapped were each spent.
    assert_eq!(faulted.instruction_budget(), Some(7));
}

#[spec_test(REQ_IB_vm_032)]
fn instruction_budget_when_stopped_then_reports_remainder() {
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.set_instruction_budget(Some(100));
    vm.run_round(0).unwrap();

    let stopped = vm.stop();

    assert_eq!(
        stopped.instruction_budget(),
        Some(100 - STEEL_THREAD_INSTRUCTIONS)
    );
}

#[spec_test(REQ_IB_vm_040)]
fn instruction_budget_when_clocks_differ_then_same_remainder() {
    let remainder_with = |clock: ManualClock| {
        let c = countdown_container();
        let mut b = VmBuffers::from_container(&c);
        b.vars[0] = ironplc_vm::Slot::from_i32(50);
        let mut vm = load_and_start(&c, &mut b).unwrap();
        vm.clock = clock;
        vm.set_instruction_budget(Some(10_000));
        for round in 0..3 {
            vm.run_round(round * 1_000).unwrap();
        }
        vm.instruction_budget()
    };

    let fast = remainder_with(ManualClock::stepping(0));
    let slow = remainder_with(ManualClock::stepping(1_000_000));

    assert_eq!(fast, slow);
    assert_eq!(fast, Some(10_000 - countdown_instructions(50) - 2 * 5));
}

/// A one-task container whose scan function is `RET_VOID` and whose task
/// has the given watchdog limit.
fn watchdog_container(watchdog_us: u64) -> Container {
    ContainerBuilder::new()
        .num_variables(1)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 1, 0)
        .add_function(FunctionId::SCAN, &[opcode::RET_VOID], 0, 1, 0)
        .add_task(freewheeling_task(0, 0, watchdog_us))
        .add_program_instance(program_instance(0, 0, 1, 0, 1))
        .max_call_depth(1)
        .build()
}

#[spec_test(REQ_IB_vm_041)]
fn instruction_budget_when_task_within_budget_overruns_watchdog_then_watchdog_traps() {
    let c = watchdog_container(100);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.clock = ManualClock::stepping(101);
    vm.set_instruction_budget(Some(10));

    let fault = vm.run_round(0).unwrap_err();

    assert_eq!(fault.trap, Trap::WatchdogTimeout(TaskId::new(0)));
    assert_eq!(vm.instruction_budget(), Some(9));
}

#[spec_test(REQ_IB_vm_041)]
fn instruction_budget_when_exhausted_in_task_that_overruns_watchdog_then_budget_traps() {
    let c = watchdog_container(100);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.clock = ManualClock::stepping(101);
    vm.set_instruction_budget(Some(0));

    let fault = vm.run_round(0).unwrap_err();

    assert_eq!(fault.trap, Trap::InstructionBudgetExhausted);
}
