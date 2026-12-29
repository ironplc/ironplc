//! VM-specific edge case tests for the TOF off-delay timer intrinsic.
//!
//! The nominal TOF matrix — IN true, before/after/at PT following the falling
//! edge, ET readout, reset on a rising edge, and two independent timers — is
//! covered by end_to_end_fb_tof.rs, which drives the same `intrinsic.rs`
//! state machine through compiled ST. These tests keep only what that file
//! does not assert: ET clamping at PT, and the cold-start case where IN was
//! never TRUE, checked on the intrinsic alone.

use crate::common::VmBuffers;
use ironplc_container::opcode;
use ironplc_container::VarIndex;
use std::time::Duration;

#[test]
fn tof_when_in_false_after_pt_then_q_false_et_clamped() {
    let c = crate::common::timer_test_container(5000, opcode::fb_type::TOF);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    // IN = TRUE first
    vm.write_variable(VarIndex::new(1), 1).unwrap();
    vm.run_round(Duration::from_micros(1_000_000)).unwrap(); // t=1s

    // IN falls
    vm.write_variable(VarIndex::new(1), 0).unwrap();
    vm.run_round(Duration::from_micros(2_000_000)).unwrap(); // t=2s: falling edge

    // After PT
    vm.run_round(Duration::from_micros(8_000_000)).unwrap(); // t=8s: 6s elapsed > 5s PT

    assert_eq!(vm.read_variable(VarIndex::new(2)).unwrap(), 0); // Q = FALSE
    assert_eq!(vm.read_variable(VarIndex::new(3)).unwrap(), 5000); // ET clamped to PT (5000 ms)
}

#[test]
fn tof_when_in_never_true_then_q_false_et_zero_every_scan() {
    let c = crate::common::timer_test_container(5000, opcode::fb_type::TOF);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    // IN = FALSE (its initial value) on every scan: no falling edge, so no
    // off-delay. Q must be FALSE from the first scan, not only once PT has
    // passed (issue 2545).
    for t in [0, 1_000_000, 4_000_000, 7_000_000, 60_000_000] {
        vm.run_round(Duration::from_micros(t)).unwrap();
        assert_eq!(
            vm.read_variable(VarIndex::new(2)).unwrap(),
            0,
            "Q at {t} us"
        );
        assert_eq!(
            vm.read_variable(VarIndex::new(3)).unwrap(),
            0,
            "ET at {t} us"
        );
    }
}

#[test]
fn tof_when_in_rises_after_idle_start_then_delay_timed_from_falling_edge() {
    let c = crate::common::timer_test_container(5000, opcode::fb_type::TOF);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    vm.run_round(Duration::from_micros(1_000_000)).unwrap(); // t=1s: IN FALSE from the start
    assert_eq!(vm.read_variable(VarIndex::new(2)).unwrap(), 0); // Q = FALSE

    vm.write_variable(VarIndex::new(1), 1).unwrap();
    vm.run_round(Duration::from_micros(3_000_000)).unwrap(); // t=3s: IN rises
    assert_eq!(vm.read_variable(VarIndex::new(2)).unwrap(), 1); // Q = TRUE

    vm.write_variable(VarIndex::new(1), 0).unwrap();
    vm.run_round(Duration::from_micros(4_000_000)).unwrap(); // t=4s: falling edge
    vm.run_round(Duration::from_micros(8_000_000)).unwrap(); // t=8s: 4s into the delay
    assert_eq!(vm.read_variable(VarIndex::new(2)).unwrap(), 1); // Q = TRUE
    assert_eq!(vm.read_variable(VarIndex::new(3)).unwrap(), 4000); // ET = 4s

    vm.run_round(Duration::from_micros(9_000_000)).unwrap(); // t=9s: PT reached
    assert_eq!(vm.read_variable(VarIndex::new(2)).unwrap(), 0); // Q = FALSE
    assert_eq!(vm.read_variable(VarIndex::new(3)).unwrap(), 5000); // ET = PT
}
