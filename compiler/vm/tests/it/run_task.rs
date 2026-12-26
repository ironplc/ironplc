//! Conformance tests for listing a program's tasks and running one chosen
//! task once at a host-given uptime (`specs/design/vm-run-task.md`).

use core::time::Duration;

use ironplc_container::{
    opcode, Container, ContainerBuilder, DebugSection, FunctionId, InstanceId, TaskEntry, TaskId,
    TaskNameEntry, TaskType, VarIndex, FLAG_HAS_SYSTEM_UPTIME,
};
use ironplc_vm::error::Trap;
use ironplc_vm::{
    resolve_cycle_time, DebugHook, FaultContext, HookAction, PauseReason, Phase, RunTaskError,
    TaskInfo, TaskStatus, Vm,
};
use spec_test_macro::spec_test;

use crate::common::{
    freewheeling_task, load_and_start, program_instance, single_function_container, ManualClock,
    VmBuffers,
};

fn us(micros: u64) -> Duration {
    Duration::from_micros(micros)
}

/// Index of the cyclic task in [`three_task_container`].
const CYCLIC: usize = 0;
/// Index of the freewheeling task, which the task table marks disabled.
const DISABLED: usize = 1;
/// Index of the event task.
const EVENT: usize = 2;
/// The cyclic task's interval.
const INTERVAL_US: u64 = 10_000;

/// The variable that task `index` of [`three_task_container`] counts its
/// scans in. Slots 0 and 1 are shared globals, so that a container can
/// declare the uptime system variables there.
fn counter_var(index: usize) -> VarIndex {
    VarIndex::new(2 + index as u16)
}

/// `var := var + 1`, with the constant 1 at pool index 0.
fn counter(var: VarIndex) -> Vec<u8> {
    let [lo, hi] = var.raw().to_le_bytes();
    vec![
        opcode::LOAD_VAR_I32,
        lo,
        hi,
        opcode::LOAD_CONST_I32,
        0,
        0,
        opcode::ADD_I32,
        opcode::STORE_VAR_I32,
        lo,
        hi,
        opcode::RET_VOID,
    ]
}

fn task(
    task_id: u16,
    priority: u16,
    task_type: TaskType,
    enabled: bool,
    interval_us: u64,
) -> TaskEntry {
    TaskEntry {
        task_id: TaskId::new(task_id),
        priority,
        task_type,
        flags: u8::from(enabled),
        interval_us,
        single_var_index: VarIndex::NO_SINGLE_VAR,
        watchdog_us: 0,
        input_image_offset: 0,
        output_image_offset: 0,
        reserved: [0; 4],
    }
}

/// Three tasks, each with one program instance that counts its scans in
/// [`counter_var`]:
///
/// | index | task_id | priority | kind         | enabled | interval      |
/// |-------|---------|----------|--------------|---------|---------------|
/// | 0     | 10      | 0        | cyclic       | yes     | `INTERVAL_US` |
/// | 1     | 11      | 1        | freewheeling | no      | 0             |
/// | 2     | 12      | 2        | event        | yes     | 0             |
///
/// The task ids differ from the indices so that a test can tell them apart.
fn three_task_container() -> Container {
    let mut builder = ContainerBuilder::new()
        .num_variables(5)
        .shared_globals_size(2)
        .add_i32_constant(1)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 0, 0)
        .add_task(task(10, 0, TaskType::Cyclic, true, INTERVAL_US))
        .add_task(task(11, 1, TaskType::Freewheeling, false, 0))
        .add_task(task(12, 2, TaskType::Event, true, 0));
    for index in 0..3 {
        let function_id = 1 + index as u16;
        builder = builder
            .add_function(
                FunctionId::new(function_id),
                &counter(counter_var(index)),
                2,
                0,
                0,
            )
            .add_program_instance(program_instance(
                index as u16,
                10 + index as u16,
                function_id,
                counter_var(index).raw(),
                1,
            ));
    }
    builder.max_call_depth(1).build()
}

/// One task whose program copies `__SYSTEM_UP_TIME` (slot 0, milliseconds)
/// into slot 2 and counts its scans in slot 3.
fn uptime_copy_container() -> Container {
    #[rustfmt::skip]
    let scan = vec![
        opcode::LOAD_VAR_I32, 0, 0,
        opcode::STORE_VAR_I32, 2, 0,
        opcode::LOAD_VAR_I32, 3, 0,
        opcode::LOAD_CONST_I32, 0, 0,
        opcode::ADD_I32,
        opcode::STORE_VAR_I32, 3, 0,
        opcode::RET_VOID,
    ];
    let mut c = ContainerBuilder::new()
        .num_variables(4)
        .shared_globals_size(2)
        .add_i32_constant(1)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 0, 0)
        .add_function(FunctionId::new(1), &scan, 2, 0, 0)
        .add_task(freewheeling_task(0, 0, 0))
        .add_program_instance(program_instance(0, 0, 1, 2, 2))
        .max_call_depth(1)
        .build();
    c.header.flags |= FLAG_HAS_SYSTEM_UPTIME;
    c
}

fn counters(vm: &ironplc_vm::VmRunning) -> [i32; 3] {
    [0, 1, 2].map(|i| vm.read_variable(counter_var(i)).unwrap())
}

fn expect_fault(result: Result<(), RunTaskError>) -> FaultContext {
    match result {
        Err(RunTaskError::Fault(ctx)) => ctx,
        other => panic!("expected a fault, got {other:?}"),
    }
}

#[spec_test(REQ_RTK_vm_001)]
fn tasks_when_listed_then_one_per_entry_in_task_table_order() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let vm = load_and_start(&c, &mut b).unwrap();

    let listed: Vec<(usize, TaskId)> = vm.tasks().map(|t| (t.index, t.task_id)).collect();

    assert_eq!(
        listed,
        vec![
            (0, TaskId::new(10)),
            (1, TaskId::new(11)),
            (2, TaskId::new(12)),
        ]
    );
}

#[spec_test(REQ_RTK_vm_002)]
fn tasks_when_listed_then_report_task_table_fields() {
    let mut c = three_task_container();
    c.task_table.tasks[CYCLIC].watchdog_us = 50_000;
    let mut b = VmBuffers::from_container(&c);
    let vm = load_and_start(&c, &mut b).unwrap();

    assert_eq!(
        vm.tasks().next(),
        Some(TaskInfo {
            index: 0,
            name: None,
            task_id: TaskId::new(10),
            priority: 0,
            kind: TaskType::Cyclic,
            interval: us(INTERVAL_US),
            watchdog: us(50_000),
            enabled: true,
        })
    );
    let disabled = vm.tasks().nth(DISABLED).unwrap();
    assert_eq!(disabled.priority, 1);
    assert!(!disabled.enabled);
}

#[spec_test(REQ_RTK_vm_003)]
fn tasks_when_kinds_differ_then_report_each_kind_and_assumed_cycle_as_cyclic() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let vm = load_and_start(&c, &mut b).unwrap();
    let kinds: Vec<TaskType> = vm.tasks().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![TaskType::Cyclic, TaskType::Freewheeling, TaskType::Event]
    );

    let mut assumed = single_function_container(&[opcode::RET_VOID], 0, &[]);
    resolve_cycle_time(&mut assumed, Some(Duration::from_millis(5)));
    let mut b = VmBuffers::from_container(&assumed);
    let vm = load_and_start(&assumed, &mut b).unwrap();
    let only = vm.tasks().next().unwrap();
    assert_eq!(only.kind, TaskType::Cyclic);
    assert_eq!(only.interval, us(5_000));
}

#[spec_test(REQ_RTK_vm_004)]
fn tasks_when_ready_and_running_then_equal() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let ready = Vm::new().load(&c, &mut b).unwrap();
    let before: Vec<TaskInfo> = ready.tasks().collect();

    let running = ready.start().unwrap();
    let after: Vec<TaskInfo> = running.tasks().collect();

    assert_eq!(before.len(), 3);
    assert_eq!(before, after);
}

#[spec_test(REQ_RTK_vm_005)]
fn task_status_when_tasks_ran_then_reports_counts_times_and_due() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.clock = ManualClock::stepping(7);

    vm.run_task(CYCLIC, us(3_000)).unwrap();

    assert_eq!(
        vm.task_status(CYCLIC),
        Some(TaskStatus {
            scan_count: 1,
            last_execute: us(7),
            max_execute: us(7),
            overrun_count: 0,
            next_due: Some(us(3_000 + INTERVAL_US)),
        })
    );
    assert_eq!(vm.task_status(EVENT).unwrap().next_due, None);
    assert_eq!(vm.task_status(DISABLED).unwrap().next_due, None);
}

#[spec_test(REQ_RTK_vm_006)]
fn task_status_when_index_past_task_table_then_none() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let vm = load_and_start(&c, &mut b).unwrap();

    assert_eq!(vm.task_status(3), None);
}

fn name_entry(task_index: u16, name: &str) -> TaskNameEntry {
    TaskNameEntry {
        task_index,
        name: name.to_string(),
    }
}

fn names(c: &Container) -> Vec<Option<String>> {
    let mut b = VmBuffers::from_container(c);
    let vm = load_and_start(c, &mut b).unwrap();
    vm.tasks().map(|t| t.name.map(str::to_string)).collect()
}

#[spec_test(REQ_RTK_vm_007)]
fn tasks_when_container_records_task_names_then_each_task_has_its_name() {
    let mut c = three_task_container();
    c.debug_section = Some(DebugSection {
        task_names: vec![
            name_entry(2, "Alarm"),
            name_entry(0, "Fast"),
            name_entry(0, "Shadowed"),
            name_entry(9, "NoSuchTask"),
        ],
        ..DebugSection::default()
    });

    assert_eq!(
        names(&c),
        vec![Some("Fast".to_string()), None, Some("Alarm".to_string())]
    );
}

#[spec_test(REQ_RTK_vm_008)]
fn tasks_when_container_records_no_task_names_then_names_are_none() {
    let mut c = three_task_container();
    assert_eq!(names(&c), vec![None, None, None]);

    c.debug_section = Some(DebugSection::default());
    assert_eq!(names(&c), vec![None, None, None]);
}

#[spec_test(REQ_RTK_vm_010)]
fn run_task_when_task_has_two_instances_then_each_runs_once_in_declaration_order() {
    // Instance 0 sets the shared global to 1; instance 1 doubles it. Once
    // each, in order, leaves 2; reversed leaves 1; instance 1 twice leaves 4.
    #[rustfmt::skip]
    let set_one = vec![
        opcode::LOAD_CONST_I32, 0, 0,
        opcode::STORE_VAR_I32, 0, 0,
        opcode::RET_VOID,
    ];
    #[rustfmt::skip]
    let double = vec![
        opcode::LOAD_VAR_I32, 0, 0,
        opcode::LOAD_VAR_I32, 0, 0,
        opcode::ADD_I32,
        opcode::STORE_VAR_I32, 0, 0,
        opcode::RET_VOID,
    ];
    let c = ContainerBuilder::new()
        .num_variables(1)
        .shared_globals_size(1)
        .add_i32_constant(1)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 0, 0)
        .add_function(FunctionId::new(1), &set_one, 1, 0, 0)
        .add_function(FunctionId::new(2), &double, 2, 0, 0)
        .add_task(freewheeling_task(0, 0, 0))
        .add_program_instance(program_instance(0, 0, 1, 1, 0))
        .add_program_instance(program_instance(1, 0, 2, 1, 0))
        .max_call_depth(1)
        .build();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_task(0, us(0)).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 2);
}

#[spec_test(REQ_RTK_vm_011)]
fn run_task_when_cyclic_task_not_due_then_runs() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.run_round(us(0)).unwrap(); // next due at INTERVAL_US

    vm.run_task(CYCLIC, us(3_000)).unwrap();

    assert_eq!(counters(&vm)[CYCLIC], 2);
}

#[spec_test(REQ_RTK_vm_012)]
fn run_task_when_task_disabled_then_runs() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_task(DISABLED, us(0)).unwrap();

    assert_eq!(counters(&vm)[DISABLED], 1);
}

#[spec_test(REQ_RTK_vm_013)]
fn run_task_when_event_task_then_runs() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_task(EVENT, us(0)).unwrap();

    assert_eq!(counters(&vm)[EVENT], 1);
}

#[spec_test(REQ_RTK_vm_014)]
fn run_task_when_other_task_due_then_runs_only_chosen_task() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    // The cyclic task is due at 0, and has the highest priority.
    vm.run_task(EVENT, us(0)).unwrap();

    assert_eq!(counters(&vm), [0, 0, 1]);
}

#[spec_test(REQ_RTK_vm_015)]
fn run_task_when_container_declares_uptime_then_program_sees_host_uptime() {
    let c = uptime_copy_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_task(0, us(2_500_000)).unwrap();

    assert_eq!(vm.uptime(), Duration::from_millis(2_500));
    assert_eq!(vm.read_variable(VarIndex::new(2)).unwrap(), 2_500);
    // `__SYSTEM_UP_LTIME` counts nanoseconds (ADR-0087).
    assert_eq!(
        vm.read_variable_i64(VarIndex::new(1)).unwrap(),
        2_500_000_000
    );
}

#[spec_test(REQ_RTK_vm_016)]
fn run_task_when_completes_then_records_scan_and_execution_times() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.clock = ManualClock::stepping(7);
    vm.run_task(EVENT, us(0)).unwrap();
    vm.clock = ManualClock::stepping(3);
    vm.run_task(EVENT, us(1_000)).unwrap();

    let status = vm.task_status(EVENT).unwrap();
    assert_eq!(status.scan_count, 2);
    assert_eq!(status.last_execute, us(3));
    assert_eq!(status.max_execute, us(7));
    assert_eq!(vm.task_status(CYCLIC).unwrap().scan_count, 0);
}

#[spec_test(REQ_RTK_vm_017)]
fn run_task_when_completes_then_counts_one_round_saturating() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.run_task(EVENT, us(0)).unwrap();
    assert_eq!(vm.scan_count(), 1);

    let mut b = VmBuffers::from_container(&c);
    let mut vm = Vm::new().load(&c, &mut b).unwrap().resume(u64::MAX);
    vm.run_task(EVENT, us(0), &mut ManualClock::default())
        .unwrap();
    assert_eq!(vm.scan_count(), u64::MAX);
}

#[spec_test(REQ_RTK_vm_018)]
fn run_task_when_run_then_time_moves_forward_only() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_task(EVENT, us(5_000)).unwrap();
    assert_eq!(vm.time(), us(5_000));
    vm.run_task(EVENT, us(2_000)).unwrap();
    assert_eq!(vm.time(), us(5_000));

    // The cyclic task fell due at 0, before the time reached, so
    // `advance_to` runs it at the time reached rather than in the past.
    vm.advance_to(us(5_001)).unwrap();
    assert_eq!(counters(&vm)[CYCLIC], 1);
    assert_eq!(vm.uptime(), us(5_000));
}

#[spec_test(REQ_RTK_vm_019)]
fn run_task_when_uptime_has_fraction_or_overflows_then_counts_whole_micros() {
    let c = uptime_copy_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_task(0, Duration::from_nanos(2_500_000_999)).unwrap();
    assert_eq!(vm.uptime(), us(2_500_000));
    assert_eq!(vm.time(), us(2_500_000));

    vm.run_task(0, Duration::MAX).unwrap();
    assert_eq!(vm.uptime(), us(u64::MAX));
    assert_eq!(vm.time(), us(u64::MAX));
}

#[spec_test(REQ_RTK_vm_020)]
fn run_task_when_instance_traps_then_fault_names_it_and_later_instances_skip() {
    // Instance 0 reads slot 1, outside its scope [0, 1); instance 1 would
    // count in slot 1.
    #[rustfmt::skip]
    let out_of_scope = vec![
        opcode::LOAD_VAR_I32, 1, 0,
        opcode::RET_VOID,
    ];
    let c = ContainerBuilder::new()
        .num_variables(2)
        .add_i32_constant(1)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 0, 0)
        .add_function(FunctionId::new(1), &out_of_scope, 1, 0, 0)
        .add_function(FunctionId::new(2), &counter(VarIndex::new(1)), 2, 0, 0)
        .add_task(freewheeling_task(4, 0, 0))
        .add_program_instance(program_instance(6, 4, 1, 0, 1))
        .add_program_instance(program_instance(7, 4, 2, 1, 1))
        .max_call_depth(1)
        .build();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    let ctx = expect_fault(vm.run_task(0, us(0)));

    assert_eq!(ctx.trap, Trap::InvalidVariableIndex(VarIndex::new(1)));
    assert_eq!(ctx.task_id, TaskId::new(4));
    assert_eq!(ctx.instance_id, InstanceId::new(6));
    assert_eq!(vm.read_variable(VarIndex::new(1)).unwrap(), 0);
}

#[spec_test(REQ_RTK_vm_021)]
fn run_task_when_execution_exceeds_watchdog_then_faults_without_recording_scan() {
    let c = ContainerBuilder::new()
        .num_variables(0)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 0, 0)
        .add_function(FunctionId::new(1), &[opcode::RET_VOID], 0, 0, 0)
        .add_task(freewheeling_task(3, 0, 5))
        .add_program_instance(program_instance(0, 3, 1, 0, 0))
        .max_call_depth(1)
        .build();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.clock = ManualClock::stepping(5);
    vm.run_task(0, us(0)).unwrap(); // exactly at the limit: no trap

    vm.clock = ManualClock::stepping(6);
    let ctx = expect_fault(vm.run_task(0, us(0)));

    assert_eq!(ctx.trap, Trap::WatchdogTimeout(TaskId::new(3)));
    assert_eq!(ctx.task_id, TaskId::new(3));
    let status = vm.task_status(0).unwrap();
    assert_eq!(status.scan_count, 1);
    assert_eq!(status.last_execute, us(5));
}

#[spec_test(REQ_RTK_vm_022)]
fn run_task_when_index_past_task_table_then_refused_and_nothing_changes() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.run_round(us(1_000)).unwrap();
    let statuses: Vec<_> = (0..3).map(|i| vm.task_status(i)).collect();

    let result = vm.run_task(3, us(9_000));

    assert!(matches!(result, Err(RunTaskError::NoSuchTask(3))));
    assert_eq!(counters(&vm), [1, 0, 0]);
    assert_eq!(vm.scan_count(), 1);
    assert_eq!(vm.uptime(), Duration::from_millis(1));
    assert_eq!(
        (0..3).map(|i| vm.task_status(i)).collect::<Vec<_>>(),
        statuses
    );
}

/// Pauses before the first instruction it sees.
struct PauseAtEntry;

impl DebugHook for PauseAtEntry {
    type Pause = PauseReason;

    fn before_instruction(&mut self, _: FunctionId, _: usize, _: u8) -> HookAction {
        HookAction::Pause(PauseReason::Entry)
    }
}

#[spec_test(REQ_RTK_vm_023)]
fn run_task_when_debug_round_paused_then_refused_and_nothing_changes() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.run_round_debug(us(1_000), &mut PauseAtEntry).unwrap();
    assert_eq!(vm.phase(), Phase::PausedAt(PauseReason::Entry));
    let depth = vm.operand_stack_depth();

    let result = vm.run_task(EVENT, us(9_000));

    assert!(matches!(result, Err(RunTaskError::Paused)));
    assert_eq!(counters(&vm), [0, 0, 0]);
    assert_eq!(vm.scan_count(), 0);
    assert_eq!(vm.uptime(), Duration::from_millis(1));
    assert_eq!(vm.task_status(EVENT).unwrap().scan_count, 0);
    assert_eq!(vm.operand_stack_depth(), depth);
    assert_eq!(vm.phase(), Phase::PausedAt(PauseReason::Entry));
}

#[spec_test(REQ_RTK_vm_024)]
fn run_task_when_clocks_differ_then_variables_match_after_each_call() {
    let c = uptime_copy_container();
    let mut fast_bufs = VmBuffers::from_container(&c);
    let mut slow_bufs = VmBuffers::from_container(&c);
    let mut fast = load_and_start(&c, &mut fast_bufs).unwrap();
    let mut slow = load_and_start(&c, &mut slow_bufs).unwrap();
    fast.clock = ManualClock::stepping(1);
    slow.clock = ManualClock::stepping(250_000);

    for uptime_us in [0, 3_000, 3_000, 10_000, 2_000_000] {
        fast.run_task(0, us(uptime_us)).unwrap();
        slow.run_task(0, us(uptime_us)).unwrap();

        for i in 0..fast.num_variables() {
            let index = VarIndex::new(i);
            assert_eq!(
                fast.read_variable_raw(index).unwrap(),
                slow.read_variable_raw(index).unwrap()
            );
        }
    }
    assert_eq!(fast.read_variable(VarIndex::new(3)).unwrap(), 5);
}

#[spec_test(REQ_RTK_vm_030)]
fn run_task_when_cyclic_then_run_round_waits_one_interval_from_host_run() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_task(CYCLIC, us(3_000)).unwrap();
    assert_eq!(vm.task_status(CYCLIC).unwrap().next_due, Some(us(13_000)));
    vm.run_round(us(3_000)).unwrap();
    vm.run_round(us(12_999)).unwrap();
    assert_eq!(counters(&vm)[CYCLIC], 1);
    vm.run_round(us(13_000)).unwrap();
    assert_eq!(counters(&vm)[CYCLIC], 2);

    vm.run_task(CYCLIC, us(u64::MAX - 1)).unwrap();
    assert_eq!(vm.task_status(CYCLIC).unwrap().next_due, Some(us(u64::MAX)));
}

#[spec_test(REQ_RTK_vm_031)]
fn run_task_when_cyclic_run_late_then_no_overrun_counted() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    vm.run_round(us(0)).unwrap(); // next due at INTERVAL_US

    // Five intervals late: run_round would count this as an overrun.
    vm.run_task(CYCLIC, us(5 * INTERVAL_US)).unwrap();

    assert_eq!(vm.task_status(CYCLIC).unwrap().overrun_count, 0);
}

#[spec_test(REQ_RTK_vm_032)]
fn run_task_when_disabled_task_run_then_run_round_still_skips_it() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_task(DISABLED, us(0)).unwrap();
    vm.run_round(us(0)).unwrap();
    vm.run_round(us(1)).unwrap();

    assert_eq!(counters(&vm)[DISABLED], 1);
    assert!(!vm.tasks().nth(DISABLED).unwrap().enabled);
}

#[spec_test(REQ_RTK_vm_033)]
fn run_round_when_event_task_then_never_runs_it() {
    let c = three_task_container();
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    for uptime_us in [0, INTERVAL_US, 2 * INTERVAL_US] {
        vm.run_round(us(uptime_us)).unwrap();
    }

    assert_eq!(counters(&vm), [3, 0, 0]);
    assert_eq!(vm.task_status(EVENT).unwrap().scan_count, 0);
}

#[test]
fn run_task_error_when_displayed_then_names_the_cause() {
    assert_eq!(
        RunTaskError::NoSuchTask(3).to_string(),
        "no task at index 3"
    );
    assert_eq!(
        RunTaskError::Paused.to_string(),
        "a debug round is paused mid-scan"
    );
    let fault = RunTaskError::Fault(FaultContext {
        trap: Trap::WatchdogTimeout(TaskId::new(4)),
        task_id: TaskId::new(4),
        instance_id: InstanceId::new(6),
    });
    assert!(fault.to_string().starts_with("task 4 instance 6 trapped: "));
}
