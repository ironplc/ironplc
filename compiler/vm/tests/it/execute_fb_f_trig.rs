//! VM tests for the two `F_TRIG` type ids of `--policy-f-trig-first-call`
//! (ADR-0049), the VM-owned conformance tests for the second application in
//! `specs/design/behavior-policies.md` (`REQ-BP-vm-011`, `REQ-BP-vm-012`).
//!
//! The behaviour is pinned here at the instruction level, one `FB_CALL` type
//! id per alternative, so it is independent of the compiler; codegen's
//! `end_to_end_fb_f_trig` covers the same alternatives from source.

use ironplc_container::opcode::{self, fb_type};
use ironplc_container::{ContainerBuilder, FunctionId, VarIndex};
use rstest::rstest;
use spec_test_macro::spec_test;
use std::time::Duration;

use crate::common::VmBuffers;

/// A container whose scan stores var[1] in `CLK` of the `F_TRIG` at data
/// offset 0, calls it with `FB_CALL type_id`, and stores its `Q` in var[2].
fn f_trig_container(type_id: u16) -> ironplc_container::Container {
    let type_id = type_id.to_le_bytes();
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        opcode::FB_LOAD_INSTANCE, 0x00, 0x00,  // push fb_ref from var[0]
        opcode::LOAD_VAR_I32,     0x01, 0x00,  // push CLK from var[1]
        opcode::FB_STORE_PARAM,   0x00,        // store to F_TRIG.CLK (field 0)
        opcode::FB_CALL,          type_id[0], type_id[1],
        opcode::FB_LOAD_PARAM,    0x01,        // load F_TRIG.Q (field 1)
        opcode::STORE_VAR_I32,    0x02, 0x00,  // store Q to var[2]
        opcode::POP,                           // discard fb_ref
        opcode::RET_VOID,
    ];
    ContainerBuilder::new()
        .num_variables(3)
        .data_region_bytes(24) // CLK, Q and the hidden M, 8 bytes each
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 0, 3, 0)
        .add_function(FunctionId::SCAN, &bytecode, 16, 3, 0)
        .init_function_id(FunctionId::INIT)
        .entry_function_id(FunctionId::SCAN)
        // Intrinsic FB calls run inline (no user frame); depth 1 suffices.
        .max_call_depth(1)
        .build()
}

/// `Q` after each round, with `CLK` set to each of `clks` in turn, of one
/// `F_TRIG` called with `FB_CALL type_id`.
fn q_after_each_round(type_id: u16, clks: &[i32]) -> Vec<i32> {
    let c = f_trig_container(type_id);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
    clks.iter()
        .map(|clk| {
            vm.write_variable(VarIndex::new(1), *clk).unwrap();
            vm.run_round(Duration::ZERO).unwrap();
            vm.read_variable(VarIndex::new(2)).unwrap()
        })
        .collect()
}

/// REQ-BP-vm-011: the first execution with `CLK` `FALSE` is an edge under
/// 0x0042 (table 45) and is not under 0x0041.
#[spec_test(REQ_BP_vm_011)]
#[rstest]
#[case::edge(fb_type::F_TRIG_FIRST_EDGE, 1)]
#[case::no_edge(fb_type::F_TRIG_NO_FIRST_EDGE, 0)]
fn vm_spec_req_bp_011_f_trig_first_call_with_clk_false(#[case] type_id: u16, #[case] q: i32) {
    assert_eq!(q_after_each_round(type_id, &[0]), vec![q]);
}

/// REQ-BP-vm-012: after the first execution, both ids report an edge
/// exactly when `CLK` falls.
#[spec_test(REQ_BP_vm_012)]
#[rstest]
#[case::edge(fb_type::F_TRIG_FIRST_EDGE)]
#[case::no_edge(fb_type::F_TRIG_NO_FIRST_EDGE)]
fn vm_spec_req_bp_012_f_trig_after_first_call_q_true_only_when_clk_falls(#[case] type_id: u16) {
    // The first round is the one REQ-BP-vm-011 pins; every later one is
    // compared.
    let q = q_after_each_round(type_id, &[0, 0, 1, 1, 0, 0, 1, 0]);
    assert_eq!(&q[1..], &[0, 0, 0, 1, 0, 0, 1]);
}

#[rstest]
#[case::edge(fb_type::F_TRIG_FIRST_EDGE)]
#[case::no_edge(fb_type::F_TRIG_NO_FIRST_EDGE)]
fn execute_when_f_trig_first_call_clk_true_then_q_false(#[case] type_id: u16) {
    assert_eq!(q_after_each_round(type_id, &[1, 0]), vec![0, 1]);
}
