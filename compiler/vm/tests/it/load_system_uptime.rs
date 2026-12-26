//! Integration tests for the `FLAG_HAS_SYSTEM_UPTIME` and
//! `FLAG_HAS_SYSTEM_TIME_OF_DAY` validation performed by `Vm::load`, and for
//! what each scan writes.
//!
//! A container with the flag set promises that `__SYSTEM_UP_TIME` and
//! `__SYSTEM_UP_LTIME` occupy variable slots 0 and 1, and every scan writes
//! them. The flag comes from disk, so `Vm::load` checks the promise before
//! any code runs rather than letting the first scan fail.

use ironplc_container::{opcode, VarIndex, FLAG_HAS_SYSTEM_TIME_OF_DAY, FLAG_HAS_SYSTEM_UPTIME};
use ironplc_vm::error::Trap;
use ironplc_vm::Vm;
use std::time::Duration;

use crate::common::{load_and_start, single_function_container, VmBuffers};

fn uptime_container(num_variables: u16) -> ironplc_container::Container {
    let mut c = single_function_container(&[opcode::RET_VOID], num_variables, &[]);
    c.header.flags |= FLAG_HAS_SYSTEM_UPTIME;
    c
}

#[test]
fn load_when_uptime_flag_set_and_no_variables_then_variable_table_too_small() {
    let c = uptime_container(0);
    let mut b = VmBuffers::from_container(&c);

    let result = Vm::new().load(&c, &mut b);

    assert_eq!(
        result.err(),
        Some(Trap::VariableTableTooSmall {
            required: 2,
            available: 0,
        })
    );
}

#[test]
fn load_when_uptime_flag_set_and_one_variable_then_variable_table_too_small() {
    let c = uptime_container(1);
    let mut b = VmBuffers::from_container(&c);

    let result = Vm::new().load(&c, &mut b);

    assert_eq!(
        result.err(),
        Some(Trap::VariableTableTooSmall {
            required: 2,
            available: 1,
        })
    );
}

#[test]
fn load_when_uptime_flag_set_and_variable_buffer_too_small_then_variable_table_too_small() {
    // The container declares enough variables, but the embedder's buffer
    // backing them is smaller -- the buffer is what the scan writes to.
    let c = uptime_container(2);
    let mut b = VmBuffers::from_container(&c);
    b.vars.truncate(1);

    let result = Vm::new().load(&c, &mut b);

    assert_eq!(
        result.err(),
        Some(Trap::VariableTableTooSmall {
            required: 2,
            available: 1,
        })
    );
}

#[test]
fn load_when_uptime_flag_clear_and_no_variables_then_runs() {
    let c = single_function_container(&[opcode::RET_VOID], 0, &[]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    assert!(vm.run_round(Duration::from_micros(1_000)).is_ok());
}

#[test]
fn run_round_when_uptime_flag_set_and_two_variables_then_writes_uptime() {
    let c = uptime_container(2);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();

    vm.run_round(Duration::from_micros(2_500_000)).unwrap();

    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 2_500);
    // `__SYSTEM_UP_LTIME` counts nanoseconds (ADR-0087).
    assert_eq!(
        vm.read_variable_i64(VarIndex::new(1)).unwrap(),
        2_500_000_000
    );
}

fn time_of_day_container(num_variables: u16, flags: u8) -> ironplc_container::Container {
    let mut c = single_function_container(&[opcode::RET_VOID], num_variables, &[]);
    c.header.flags |= FLAG_HAS_SYSTEM_TIME_OF_DAY | flags;
    c
}

#[test]
fn load_when_time_of_day_flag_set_and_no_slot_then_variable_table_too_small() {
    for (flags, available) in [(0, 0), (FLAG_HAS_SYSTEM_UPTIME, 2)] {
        let c = time_of_day_container(available, flags);
        let mut b = VmBuffers::from_container(&c);

        let result = Vm::new().load(&c, &mut b);

        assert_eq!(
            result.err(),
            Some(Trap::VariableTableTooSmall {
                required: available + 1,
                available,
            })
        );
    }
}

#[test]
fn run_round_when_time_of_day_flag_set_then_writes_start_plus_uptime() {
    for (flags, slot) in [(0, 0), (FLAG_HAS_SYSTEM_UPTIME, 2)] {
        let c = time_of_day_container(slot + 1, flags);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = load_and_start(&c, &mut b).unwrap();
        vm.set_start_time_of_day(Duration::from_millis(1_500));

        vm.run_round(Duration::from_micros(2_000_999)).unwrap();

        assert_eq!(vm.read_variable(VarIndex::new(slot)).unwrap(), 3_500);
    }
}

#[test]
fn run_round_when_time_of_day_passes_midnight_then_wraps() {
    const DAY: u64 = 24 * 60 * 60;
    let c = time_of_day_container(1, 0);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = load_and_start(&c, &mut b).unwrap();
    // A start past a day is taken modulo a day.
    vm.set_start_time_of_day(Duration::from_secs(2 * DAY - 1));

    vm.run_round(Duration::from_secs(5 * DAY + 3)).unwrap();
    assert_eq!(vm.read_variable(VarIndex::new(0)).unwrap(), 2_000);

    vm.run_round(Duration::MAX).unwrap();
    let time_of_day = vm.read_variable(VarIndex::new(0)).unwrap();
    assert!((0..DAY as i32 * 1_000).contains(&time_of_day));
}
