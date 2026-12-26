//! Integration tests for the VM debug engine (Phase 3): the pause-capable
//! [`DebugHook`], call/return depth callbacks, and the re-entrant
//! `run_round_debug` driver.

use crate::common::{single_function_container, steel_thread_container, VmBuffers};
use core::time::Duration;
use ironplc_container::{opcode, ContainerBuilder, FunctionId, VarIndex};
use ironplc_vm::error::Trap;
use ironplc_vm::{
    BreakpointTable, DebugHook, DebuggerHook, HookAction, PauseReason, Phase, RoundOutcome,
};

/// Builds a container with init (RET_VOID), a scan entry function, and
/// additional user functions starting at function id 2.
fn call_container(
    scan_bytecode: &[u8],
    user_functions: &[(&[u8], u16, u16, u16)],
    num_vars: u16,
    i32_constants: &[i32],
) -> ironplc_container::Container {
    let init_bytecode = [opcode::RET_VOID];
    let mut builder = ContainerBuilder::new().num_variables(num_vars);
    for &c in i32_constants {
        builder = builder.add_i32_constant(c);
    }
    builder = builder
        .add_function(FunctionId::INIT, &init_bytecode, 0, num_vars, 0)
        .add_function(FunctionId::SCAN, scan_bytecode, 16, num_vars, 0);
    for (i, (bytecode, max_stack, num_locals, num_params)) in user_functions.iter().enumerate() {
        builder = builder.add_function(
            FunctionId::new((i + 2) as u16),
            bytecode,
            *max_stack,
            *num_locals,
            *num_params,
        );
    }
    builder
        .init_function_id(FunctionId::INIT)
        .entry_function_id(FunctionId::SCAN)
        // Call tests nest SCAN -> callee (2 frames); depth 2 fits every
        // debug scenario including the single-level CALL cases.
        .max_call_depth(2)
        .build()
}

/// A hook that records the sequence of instruction / call / return events
/// and never pauses.
#[derive(Default)]
struct RecordingHook {
    events: Vec<Event>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Instr(FunctionId, usize),
    Call(FunctionId),
    Return(Option<FunctionId>),
}

impl DebugHook for RecordingHook {
    type Pause = PauseReason;

    fn before_instruction(&mut self, function_id: FunctionId, pc: usize, _op: u8) -> HookAction {
        self.events.push(Event::Instr(function_id, pc));
        HookAction::Continue
    }
    fn before_call(&mut self, callee: FunctionId) {
        self.events.push(Event::Call(callee));
    }
    fn after_return(&mut self, returning_to: Option<FunctionId>) {
        self.events.push(Event::Return(returning_to));
    }
}

/// Scan calls a doubling function, so the debug driver should observe a
/// `before_call` bracketing the callee's instructions and `after_return`
/// callbacks that mirror each frame pop.
#[test]
fn run_round_debug_when_call_then_call_and_return_callbacks_bracket_callee() {
    // Function 2 (var_offset=2, one param at var[2]): doubles its argument.
    #[rustfmt::skip]
    let func_body: Vec<u8> = vec![
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::ADD_I32,
        opcode::RET,
    ];
    // Scan: push 21, call func 2, store result to var[0], return.
    #[rustfmt::skip]
    let scan_bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::CALL, 0x02, 0x00, 0x02, 0x00,
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::RET_VOID,
    ];

    let c = call_container(&scan_bytecode, &[(&func_body, 4, 1, 1)], 3, &[21]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let mut hook = RecordingHook::default();
    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Completed);
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 42);

    let func2 = FunctionId::new(2);

    // Exactly one call, to func 2.
    let calls: Vec<FunctionId> = hook
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Call(f) => Some(*f),
            _ => None,
        })
        .collect();
    assert_eq!(calls, vec![func2]);

    // Two returns: func2 -> SCAN, then SCAN -> None (outermost).
    let returns: Vec<Option<FunctionId>> = hook
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Return(r) => Some(*r),
            _ => None,
        })
        .collect();
    assert_eq!(returns, vec![Some(FunctionId::SCAN), None]);

    // The call event precedes every func2 instruction, and the first return
    // (to SCAN) follows them — the callee's instructions are bracketed.
    let call_idx = hook
        .events
        .iter()
        .position(|e| matches!(e, Event::Call(_)))
        .unwrap();
    let return_to_scan_idx = hook
        .events
        .iter()
        .position(|e| matches!(e, Event::Return(Some(_))))
        .unwrap();
    let func2_instr_idxs: Vec<usize> = hook
        .events
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match e {
            Event::Instr(f, _) if *f == func2 => Some(i),
            _ => None,
        })
        .collect();
    assert!(!func2_instr_idxs.is_empty(), "callee ran no instructions");
    assert!(func2_instr_idxs.iter().all(|&i| i > call_idx));
    assert!(func2_instr_idxs.iter().all(|&i| i < return_to_scan_idx));
}

#[test]
fn run_round_debug_when_breakpoint_in_entry_then_pauses_there_and_resumes_to_completion() {
    // Steel-thread scan: x := 10; y := x + 32. Its bytecode offsets
    // (documented on `steel_thread_bytecode`) are what the breakpoint at 6
    // below refers to.
    let c = steel_thread_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let mut table = BreakpointTable::new();
    let id = table.add(FunctionId::SCAN, 6); // LOAD_VAR x, after x := 10
    let mut hook = DebuggerHook::new(&table);

    // First round pauses at the breakpoint.
    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Paused(PauseReason::Breakpoint(id)));
    assert_eq!(vm.phase(), Phase::PausedAt(PauseReason::Breakpoint(id)));

    // The top frame sits exactly on the breakpoint instruction.
    let frames = vm.debug_frames();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].function_id, FunctionId::SCAN);
    assert_eq!(frames[0].pc, 6);

    // x has been assigned (offset 3 executed), y not yet.
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 10);
    assert_eq!(vm.read_variable(VarIndex::new(1)).unwrap(), 0);

    // Resuming completes the scan; final state matches an unhooked run.
    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Completed);
    assert_eq!(vm.phase(), Phase::CompletedScan);
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 10);
    assert_eq!(vm.read_variable(VarIndex::new(1)).unwrap(), 42);
}

#[test]
fn run_round_debug_when_breakpoint_in_callee_then_frame_stack_shows_caller_beneath() {
    // Same doubling function as the callback test.
    #[rustfmt::skip]
    let func_body: Vec<u8> = vec![
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::ADD_I32,
        opcode::RET,
    ];
    #[rustfmt::skip]
    let scan_bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::CALL, 0x02, 0x00, 0x02, 0x00,
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    let c = call_container(&scan_bytecode, &[(&func_body, 4, 1, 1)], 3, &[21]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let func2 = FunctionId::new(2);
    let mut table = BreakpointTable::new();
    let id = table.add(func2, 3); // second LOAD_VAR inside the callee
    let mut hook = DebuggerHook::new(&table);

    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Paused(PauseReason::Breakpoint(id)));

    // Two frames: SCAN beneath, callee on top at the breakpoint offset.
    let frames = vm.debug_frames();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].function_id, FunctionId::SCAN);
    assert_eq!(frames[1].function_id, func2);
    assert_eq!(frames[1].pc, 3);

    // Resume runs to completion with the correct result.
    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Completed);
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 42);
}

/// Pauses before every instruction, advancing exactly one instruction per
/// resume, so a full scan is replayed one boundary at a time.
#[derive(Default)]
struct PauseEachInstruction {
    skip: bool,
    instructions: usize,
}

impl DebugHook for PauseEachInstruction {
    type Pause = PauseReason;

    fn before_instruction(&mut self, _f: FunctionId, _pc: usize, _op: u8) -> HookAction {
        if self.skip {
            self.skip = false;
            self.instructions += 1;
            HookAction::Continue
        } else {
            self.skip = true;
            HookAction::Pause(PauseReason::Step)
        }
    }
}

#[test]
fn run_round_debug_when_paused_at_every_instruction_then_final_state_matches_unhooked_run() {
    #[rustfmt::skip]
    let func_body: Vec<u8> = vec![
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::ADD_I32,
        opcode::RET,
    ];
    #[rustfmt::skip]
    let scan_bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::CALL, 0x02, 0x00, 0x02, 0x00,
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::RET_VOID,
    ];

    // Reference: an ordinary unhooked scan.
    let c = call_container(&scan_bytecode, &[(&func_body, 4, 1, 1)], 3, &[21]);
    let mut rb = VmBuffers::from_container(&c);
    let mut reference = crate::common::load_and_start(&c, &mut rb).unwrap();
    reference.run_round(Duration::ZERO).unwrap();
    let ref_vars: Vec<i32> = (0..3)
        .map(|i| reference.read_variable(VarIndex::new(i)).unwrap())
        .collect();
    let ref_data = reference.data_region().to_vec();

    // Hooked: resume one instruction at a time until the scan completes.
    let mut db = VmBuffers::from_container(&c);
    let mut debugged = crate::common::load_and_start(&c, &mut db).unwrap();
    let mut hook = PauseEachInstruction::default();
    let mut rounds = 0;
    loop {
        rounds += 1;
        assert!(rounds < 1000, "pause/resume did not converge");
        match debugged.run_round_debug(Duration::ZERO, &mut hook).unwrap() {
            RoundOutcome::Paused(_) => continue,
            RoundOutcome::Completed | RoundOutcome::PausedAfterScan => break,
        }
    }

    assert!(hook.instructions > 0);
    let got_vars: Vec<i32> = (0..3)
        .map(|i| debugged.read_variable(VarIndex::new(i)).unwrap())
        .collect();
    assert_eq!(got_vars, ref_vars);
    assert_eq!(debugged.data_region(), ref_data.as_slice());
}

#[test]
fn run_round_debug_when_trap_then_returns_fault_and_phase_faulted() {
    // A single invalid opcode traps immediately.
    let c = single_function_container(&[0xFF], 0, &[]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let table = BreakpointTable::new();
    let mut hook = DebuggerHook::new(&table);
    let err = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap_err();
    assert_eq!(err.trap, Trap::InvalidInstruction(0xFF));
    assert_eq!(vm.phase(), Phase::Faulted);
}

/// Runs one debug round of `container`, which must trap, and returns the trap
/// with the `(function, pc)` of each frame it left, outermost first.
fn trap_and_frames(container: &ironplc_container::Container) -> (Trap, Vec<(FunctionId, usize)>) {
    let mut b = VmBuffers::from_container(container);
    let mut vm = crate::common::load_and_start(container, &mut b).unwrap();
    let table = BreakpointTable::new();
    let mut hook = DebuggerHook::new(&table);
    let fault = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap_err();
    let frames = vm
        .debug_frames()
        .iter()
        .map(|f| (f.function_id, f.pc))
        .collect();
    (fault.trap, frames)
}

/// Divides by zero at offset 2.
const DIVIDE_BY_ZERO: [u8; 4] = [
    opcode::LOAD_TRUE,
    opcode::LOAD_FALSE,
    opcode::DIV_I32,
    opcode::RET_VOID,
];

#[test]
fn debug_frames_when_trap_in_entry_then_pc_is_the_failing_instruction() {
    let c = call_container(&DIVIDE_BY_ZERO, &[], 1, &[]);

    let (trap, frames) = trap_and_frames(&c);

    assert_eq!(trap, Trap::DivideByZero);
    assert_eq!(frames, vec![(FunctionId::SCAN, 2)]);
}

#[test]
fn debug_frames_when_trap_has_operand_bytes_then_pc_is_the_opcode() {
    // The variable index is out of range, which the VM finds only after it
    // has read the operand bytes.
    let scan = [
        opcode::LOAD_TRUE,
        opcode::STORE_VAR_I32,
        0x63,
        0x00,
        opcode::RET_VOID,
    ];
    let c = call_container(&scan, &[], 1, &[]);

    let (_, frames) = trap_and_frames(&c);

    assert_eq!(frames, vec![(FunctionId::SCAN, 1)]);
}

#[test]
fn debug_frames_when_trap_in_callee_then_caller_is_beneath() {
    #[rustfmt::skip]
    let scan = [
        opcode::CALL, 0x02, 0x00, 0x01, 0x00,
        opcode::RET_VOID,
    ];
    let c = call_container(&scan, &[(&DIVIDE_BY_ZERO, 2, 0, 0)], 1, &[]);

    let (trap, frames) = trap_and_frames(&c);

    assert_eq!(trap, Trap::DivideByZero);
    // The caller holds its return address, just past the five-byte CALL.
    assert_eq!(frames, vec![(FunctionId::SCAN, 5), (FunctionId::new(2), 2)]);
}

#[test]
fn debug_frames_when_call_overflows_frame_stack_then_pc_is_the_call() {
    // `call_container` allows two frames: SCAN and one callee. The callee's
    // own call has nowhere to go.
    #[rustfmt::skip]
    let scan = [
        opcode::CALL, 0x02, 0x00, 0x01, 0x00,
        opcode::RET_VOID,
    ];
    #[rustfmt::skip]
    let callee = [
        opcode::LOAD_TRUE,
        opcode::POP,
        opcode::CALL, 0x03, 0x00, 0x01, 0x00,
        opcode::RET_VOID,
    ];
    let c = call_container(
        &scan,
        &[(&callee, 1, 0, 0), (&[opcode::RET_VOID], 0, 0, 0)],
        1,
        &[],
    );

    let (trap, frames) = trap_and_frames(&c);

    assert_eq!(trap, Trap::CallStackOverflow);
    assert_eq!(frames, vec![(FunctionId::SCAN, 5), (FunctionId::new(2), 2)]);
}

#[test]
fn debug_frames_when_trap_after_resume_then_replaces_the_paused_frames() {
    #[rustfmt::skip]
    let scan = [
        opcode::CALL, 0x02, 0x00, 0x01, 0x00,
        opcode::RET_VOID,
    ];
    let c = call_container(&scan, &[(&DIVIDE_BY_ZERO, 2, 0, 0)], 1, &[]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
    let table = BreakpointTable::new();
    let mut hook = DebuggerHook::new(&table);
    hook.stop_on_entry();
    vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(vm.debug_frames().len(), 1);

    vm.run_round_debug(Duration::ZERO, &mut hook).unwrap_err();

    assert_eq!(vm.debug_frames().len(), 2);
    assert_eq!(vm.debug_frames()[1].pc, 2);
}

/// Container whose scan calls a doubling function, with fixed offsets used by
/// the stepping tests: LOAD_CONST\@0, CALL\@3, STORE\@8, RET_VOID\@11; the
/// callee runs LOAD_VAR\@0, LOAD_VAR\@3, ADD\@6, RET\@7.
fn stepping_container() -> ironplc_container::Container {
    #[rustfmt::skip]
    let func_body: Vec<u8> = vec![
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::LOAD_VAR_I32, 0x02, 0x00,
        opcode::ADD_I32,
        opcode::RET,
    ];
    #[rustfmt::skip]
    let scan_bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x00, 0x00,   // @0
        opcode::CALL, 0x02, 0x00, 0x02, 0x00, // @3
        opcode::STORE_VAR_I32, 0x00, 0x00,    // @8
        opcode::RET_VOID,                     // @11
    ];
    call_container(&scan_bytecode, &[(&func_body, 4, 1, 1)], 3, &[21])
}

#[test]
fn run_round_debug_when_step_over_call_then_lands_after_call_in_caller() {
    let c = stepping_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let mut table = BreakpointTable::new();
    table.add(FunctionId::SCAN, 3); // the CALL
    let mut hook = DebuggerHook::new(&table);

    // Pause on the CALL.
    assert!(matches!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::Paused(PauseReason::Breakpoint(_))
    ));
    assert_eq!(vm.debug_frames().last().unwrap().pc, 3);

    // Step over the call: land on the next instruction in SCAN, not inside
    // the callee.
    hook.step_over();
    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Paused(PauseReason::Step));
    let frames = vm.debug_frames();
    assert_eq!(frames.len(), 1, "must be back in the caller only");
    assert_eq!(frames[0].function_id, FunctionId::SCAN);
    assert_eq!(frames[0].pc, 8); // STORE, immediately after the CALL
}

#[test]
fn run_round_debug_when_step_in_call_then_lands_on_first_callee_instruction() {
    let c = stepping_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let mut table = BreakpointTable::new();
    table.add(FunctionId::SCAN, 3); // the CALL
    let mut hook = DebuggerHook::new(&table);

    assert!(matches!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::Paused(PauseReason::Breakpoint(_))
    ));

    // Step in: descend into the callee, landing on its first instruction.
    hook.step_in();
    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Paused(PauseReason::Step));
    let frames = vm.debug_frames();
    assert_eq!(frames.len(), 2, "must have descended one frame");
    assert_eq!(frames[0].function_id, FunctionId::SCAN);
    assert_eq!(frames[1].function_id, FunctionId::new(2));
    assert_eq!(frames[1].pc, 0);
}

#[test]
fn run_round_debug_when_step_out_of_callee_then_lands_in_caller_after_call() {
    let c = stepping_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let func2 = FunctionId::new(2);
    let mut table = BreakpointTable::new();
    table.add(func2, 0); // first instruction inside the callee
    let mut hook = DebuggerHook::new(&table);

    // Pause inside the callee.
    assert!(matches!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::Paused(PauseReason::Breakpoint(_))
    ));
    assert_eq!(vm.debug_frames().len(), 2);

    // Step out: run the callee to its return, landing back in SCAN just
    // after the CALL.
    hook.step_out();
    let outcome = vm.run_round_debug(Duration::ZERO, &mut hook).unwrap();
    assert_eq!(outcome, RoundOutcome::Paused(PauseReason::Step));
    let frames = vm.debug_frames();
    assert_eq!(frames.len(), 1, "must have returned to the caller");
    assert_eq!(frames[0].function_id, FunctionId::SCAN);
    assert_eq!(frames[0].pc, 8);
}

/// A scan that increments `var[0]` by one and returns: `LOAD_VAR\@0,
/// LOAD_CONST\@3, ADD\@6, STORE\@7, RET_VOID\@10`. Running the cycle out is
/// observable as `var[0]` advancing by one.
fn incrementing_scan_container() -> ironplc_container::Container {
    #[rustfmt::skip]
    let scan_bytecode: Vec<u8> = vec![
        opcode::LOAD_VAR_I32, 0x00, 0x00,   // @0
        opcode::LOAD_CONST_I32, 0x00, 0x00, // @3
        opcode::ADD_I32,                    // @6
        opcode::STORE_VAR_I32, 0x00, 0x00,  // @7
        opcode::RET_VOID,                   // @10
    ];
    call_container(&scan_bytecode, &[], 1, &[1])
}

#[test]
fn run_round_debug_when_step_scan_then_runs_the_cycle_out_and_pauses_after_scan() {
    let c = incrementing_scan_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let mut table = BreakpointTable::new();
    table.add(FunctionId::SCAN, 7); // the STORE, before the increment lands

    // Pause mid-scan: the increment has not been stored yet.
    let mut hook = DebuggerHook::new(&table);
    assert!(matches!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::Paused(PauseReason::Breakpoint(_))
    ));
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 0);
    assert_eq!(vm.scan_count(), 0);

    // A scan step finishes the cycle rather than stopping at an instruction.
    hook.step_scan();
    assert_eq!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::PausedAfterScan
    );
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 1);
    assert_eq!(vm.scan_count(), 1, "the cycle completed, outputs and all");
    assert!(
        vm.debug_frames().is_empty(),
        "the frame stack drains at a scan boundary -- which is why the DAP \
         server lands the step on the next scan's first instruction instead"
    );
}

#[test]
fn run_round_debug_when_scan_step_landing_then_stops_at_next_scan_first_instruction() {
    let c = incrementing_scan_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    // Run one cycle out with a scan step armed from the top of the scan.
    let table = BreakpointTable::new();
    let mut hook = DebuggerHook::new(&table);
    hook.step_scan();
    assert_eq!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::PausedAfterScan
    );

    // The landing round: a fresh hook (the DAP loop rebuilds one per round)
    // stops before the first instruction of the *new* scan.
    let mut hook = DebuggerHook::new(&table);
    hook.land_scan_step();
    assert_eq!(
        vm.run_round_debug(Duration::from_micros(1000), &mut hook)
            .unwrap(),
        RoundOutcome::Paused(PauseReason::Step)
    );
    let frames = vm.debug_frames();
    assert_eq!(frames.len(), 1, "the entry frame is live for inspection");
    assert_eq!(frames[0].function_id, FunctionId::SCAN);
    assert_eq!(frames[0].pc, 0);
    // Nothing of the new scan has run yet, so the stop shows the finished
    // cycle's values.
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 1);
    assert_eq!(vm.scan_count(), 1);
}

#[test]
fn run_round_debug_when_step_scan_spans_a_call_then_does_not_stop_on_return() {
    // A scan step is not a step-out: returning to a shallower frame mid-scan
    // is not a landing, so the cycle runs to its end.
    let c = stepping_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let mut table = BreakpointTable::new();
    table.add(FunctionId::new(2), 0); // inside the callee
    let mut hook = DebuggerHook::new(&table);
    assert!(matches!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::Paused(PauseReason::Breakpoint(_))
    ));
    assert_eq!(vm.debug_frames().len(), 2);

    hook.step_scan();
    assert_eq!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::PausedAfterScan
    );
    // The callee's result was stored: the whole scan ran.
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 42);
}

#[test]
fn run_round_debug_when_breakpoint_during_step_scan_then_stops_at_the_breakpoint() {
    // A breakpoint inside the stepped-over cycle wins, exactly as it does
    // mid-`step_over`, and the scan does not complete.
    let c = incrementing_scan_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let mut table = BreakpointTable::new();
    table.add(FunctionId::SCAN, 0);
    table.add(FunctionId::SCAN, 7);
    let mut hook = DebuggerHook::new(&table);
    assert!(matches!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::Paused(PauseReason::Breakpoint(_))
    ));
    assert_eq!(vm.debug_frames().last().unwrap().pc, 0);

    hook.step_scan();
    assert!(matches!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::Paused(PauseReason::Breakpoint(_))
    ));
    assert_eq!(vm.debug_frames().last().unwrap().pc, 7);
    assert_eq!(vm.scan_count(), 0, "the cycle never finished");
}

#[test]
fn run_round_debug_when_no_step_scan_then_completed_scan_is_not_a_pause() {
    // The `step_in_flight` default must not turn every completed scan into a
    // stop for hooks that never arm a step.
    let c = incrementing_scan_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let table = BreakpointTable::new();
    let mut hook = DebuggerHook::new(&table);
    assert_eq!(
        vm.run_round_debug(Duration::ZERO, &mut hook).unwrap(),
        RoundOutcome::Completed
    );
}

#[test]
fn uptime_when_scan_resumed_then_keeps_the_starting_clock() {
    // The uptime a debugger shows is the one the paused code is executing
    // against, so resuming a scan must not adopt the resume call's clock --
    // only a fresh scan moves it.
    let c = incrementing_scan_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    let mut table = BreakpointTable::new();
    table.add(FunctionId::SCAN, 7);
    let mut hook = DebuggerHook::new(&table);

    // Fresh scan at 5 ms: the pause reports that scan's clock.
    assert!(matches!(
        vm.run_round_debug(Duration::from_micros(5_000), &mut hook)
            .unwrap(),
        RoundOutcome::Paused(PauseReason::Breakpoint(_))
    ));
    assert_eq!(vm.uptime(), Duration::from_millis(5));

    // Resuming the same scan with a later clock leaves it where it was.
    hook.suppress_next_breakpoint();
    assert_eq!(
        vm.run_round_debug(Duration::from_micros(9_000), &mut hook)
            .unwrap(),
        RoundOutcome::Completed
    );
    assert_eq!(vm.uptime(), Duration::from_millis(5));

    // The next scan is fresh, so it picks the new clock up.
    let mut hook = DebuggerHook::new(&table);
    assert!(matches!(
        vm.run_round_debug(Duration::from_micros(11_000), &mut hook)
            .unwrap(),
        RoundOutcome::Paused(PauseReason::Breakpoint(_))
    ));
    assert_eq!(vm.uptime(), Duration::from_millis(11));
}
