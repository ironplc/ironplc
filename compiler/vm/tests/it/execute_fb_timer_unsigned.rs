//! Timers whose `PT` and `ET` are unsigned counts of milliseconds, under the
//! `unsigned-ms` storage of `TIME` (ADR-0088, REQ-BP-vm-017).
//!
//! A `PT` of 2^31 ms, just past the signed range, is negative to a signed
//! timer, which expires at once, and about 24.9 days to an unsigned one,
//! which times all of it.

use crate::common::VmBuffers;
use ironplc_container::opcode;
use ironplc_container::VarIndex;
use spec_test_macro::spec_test;
use std::time::Duration;

/// 2^31 ms, the first count past the signed range, as the bits a `TIME`
/// slot holds.
const PT_BITS: i32 = i32::MIN;
/// 2^31 ms in microseconds.
const PT_US: u64 = 2_147_483_648_000;
/// When IN rises, in microseconds.
const START_US: u64 = 1_000_000;

/// Runs a timer of type `type_id` with IN TRUE from `START_US`, then once
/// more at `START_US + after_us`, and returns `(Q, ET)`.
fn run_timer(type_id: u16, after_us: u64) -> (i32, i32) {
    let c = crate::common::timer_test_container(PT_BITS, type_id);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
    vm.write_variable(VarIndex::new(1), 1).unwrap(); // IN = TRUE
    vm.run_round(Duration::from_micros(START_US)).unwrap(); // rising edge
    vm.run_round(Duration::from_micros(START_US + after_us))
        .unwrap();
    (
        vm.read_variable(VarIndex::new(2)).unwrap(),
        vm.read_variable(VarIndex::new(3)).unwrap(),
    )
}

#[spec_test(REQ_BP_vm_017)]
fn ton_unsigned_when_pt_past_signed_range_then_times_it_in_full() {
    // One second short of PT: still timing, ET counts up.
    let (q, et) = run_timer(opcode::fb_type::TON_UNSIGNED, PT_US - 1_000_000);
    assert_eq!(q, 0);
    assert_eq!(et as u32, 2_147_482_648);

    // At PT: expired, ET clamped to PT.
    let (q, et) = run_timer(opcode::fb_type::TON_UNSIGNED, PT_US);
    assert_eq!(q, 1);
    assert_eq!(et, PT_BITS);
}

#[test]
fn ton_signed_when_pt_bits_past_signed_range_then_reads_negative_and_expires() {
    // The same bits are a negative PT to the signed timer.
    let (q, _) = run_timer(opcode::fb_type::TON, 1_000_000);
    assert_eq!(q, 1);
}

#[test]
fn tp_unsigned_when_pt_past_signed_range_then_pulse_lasts_it() {
    let (q, _) = run_timer(opcode::fb_type::TP_UNSIGNED, PT_US - 1_000_000);
    assert_eq!(q, 1);
}

#[test]
fn tof_unsigned_when_in_true_then_q_true() {
    let (q, et) = run_timer(opcode::fb_type::TOF_UNSIGNED, 1_000_000);
    assert_eq!((q, et), (1, 0));
}
