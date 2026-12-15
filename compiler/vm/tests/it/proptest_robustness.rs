//! Property-based tests for VM robustness.
//!
//! These tests verify that the VM never panics on arbitrary input -- bytecode
//! and the container fields around it -- and that arithmetic identities hold
//! across the full value range.

use crate::common::ManualClock;
use ironplc_container::opcode;
use ironplc_vm::{Slot, Vm, VmBuffers};
use proptest::prelude::*;
use std::time::Duration;

/// A `u16` drawn mostly from the boundaries where index arithmetic goes
/// wrong (0, 1 and the top of the range), and otherwise from anywhere.
fn edge_u16() -> impl Strategy<Value = u16> {
    prop_oneof![
        Just(0u16),
        Just(1u16),
        Just(0xFFFEu16),
        Just(0xFFFFu16),
        0u16..8,
        any::<u16>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    #[test]
    fn execute_when_arbitrary_bytecode_then_never_panics(
        bytecode in proptest::collection::vec(any::<u8>(), 0..512)
    ) {
        // Provide a generous container so that valid-looking operand
        // indices have something to hit rather than always trapping
        // on the first operand.
        let constants: Vec<i32> = (0..256).collect();
        let c = crate::common::single_function_container(&bytecode, 256, &constants);
        let mut b = VmBuffers::from_container(&c);
        // A container the VM rejects at load, such as one that calls a
        // block of no known type, never runs.
        if let Ok(ready) = Vm::new().load(&c, &mut b) {
            if let Ok(mut vm) = ready.start() {
                // We don't care whether it succeeds or traps --
                // only that it doesn't panic.
                let _ = vm.run_round(Duration::ZERO, &mut ManualClock::default());
            }
        }
    }
}

/// A `u64` biased toward the edges where scheduler arithmetic can overflow.
fn edge_biased_u64() -> impl Strategy<Value = u64> {
    prop_oneof![
        Just(0),
        Just(1),
        Just(1 << 63),
        Just(u64::MAX - 1),
        Just(u64::MAX),
        any::<u64>(),
    ]
}

proptest! {
    #[test]
    fn run_round_when_cyclic_interval_and_uptime_arbitrary_then_never_panics(
        interval_us in edge_biased_u64(),
        uptimes_us in proptest::collection::vec(edge_biased_u64(), 1..8),
    ) {
        let c = crate::scenarios::cyclic_task_container(interval_us);
        let mut b = VmBuffers::from_container(&c);
        let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
        for uptime_us in uptimes_us {
            prop_assert!(vm.run_round(Duration::from_micros(uptime_us)).is_ok());
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    /// The header and task table come from the file as much as the bytecode
    /// does, so they are randomised too: header `flags`, a small variable
    /// count, the shared-globals size and the program instance's variable
    /// range. Each program starts with a variable access at an edge index so
    /// the scope check sees those values.
    ///
    /// The VM is loaded with `Vm::load` directly rather than
    /// `load_and_start`, because rejecting the container at load is one of
    /// the outcomes the property accepts.
    #[test]
    fn execute_when_arbitrary_header_and_instance_range_then_never_panics(
        access_opcode in prop_oneof![Just(opcode::LOAD_VAR_I32), Just(opcode::STORE_VAR_I32)],
        access_index in edge_u16(),
        tail in proptest::collection::vec(any::<u8>(), 0..64),
        flags in any::<u8>(),
        num_variables in 0u16..8,
        shared_globals_size in edge_u16(),
        var_table_offset in edge_u16(),
        var_table_count in edge_u16(),
    ) {
        let [lo, hi] = access_index.to_le_bytes();
        let mut bytecode = vec![access_opcode, lo, hi];
        bytecode.extend_from_slice(&tail);
        let constants: Vec<i32> = (0..16).collect();
        let mut c = crate::common::single_function_container(&bytecode, num_variables, &constants);
        c.header.flags = flags;
        c.task_table.shared_globals_size = shared_globals_size;
        c.task_table.programs[0].var_table_offset = var_table_offset;
        c.task_table.programs[0].var_table_count = var_table_count;

        let mut b = VmBuffers::from_container(&c);
        if let Ok(ready) = Vm::new().load(&c, &mut b) {
            if let Ok(mut vm) = ready.start() {
                // Succeeding and trapping are both fine; panicking is not.
                let _ = vm.run_round(Duration::ZERO, &mut ManualClock::default());
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    // The header flags, the declared variable count and the embedder's
    // variable buffer all come from outside the VM, and `resume` lets the
    // embedder pick the starting scan count. Whatever their combination,
    // loading either rejects the container or every scan runs without
    // panicking.
    #[test]
    fn run_round_when_arbitrary_flags_and_variable_slots_then_never_panics(
        flags in any::<u8>(),
        num_vars in 0u16..4,
        var_capacity in 0usize..4,
        initial_scan_count in prop_oneof![Just(u64::MAX), any::<u64>()],
        uptime_us in any::<u64>(),
    ) {
        let mut c = crate::common::single_function_container(&[opcode::RET_VOID], num_vars, &[]);
        c.header.flags = flags;
        let mut b = VmBuffers::from_container(&c);
        b.vars.resize(var_capacity, Slot::default());
        if let Ok(ready) = Vm::new().load(&c, &mut b) {
            let mut vm = ready.resume(initial_scan_count);
            let mut clock = ManualClock::default();
            let _ = vm.run_round(Duration::from_micros(uptime_us), &mut clock);
            let _ = vm.run_round(Duration::from_micros(uptime_us), &mut clock);
        }
    }
}

proptest! {
    #[test]
    fn execute_when_add_i32_with_zero_then_identity(a in any::<i32>()) {
        #[rustfmt::skip]
        let bytecode: Vec<u8> = vec![
            0x00, 0x00, 0x00,  // LOAD_CONST_I32 pool[0]  (a)
            0x00, 0x01, 0x00,  // LOAD_CONST_I32 pool[1]  (0)
            0x20,              // ADD_I32
            0x10, 0x00, 0x00,  // STORE_VAR_I32 var[0]
            0x8C,              // RET_VOID
        ];
        let result = crate::common::run_and_read_i32(&bytecode, 1, &[a, 0]);
        prop_assert_eq!(result, a);
    }

    #[test]
    fn execute_when_mul_i32_with_one_then_identity(a in any::<i32>()) {
        #[rustfmt::skip]
        let bytecode: Vec<u8> = vec![
            0x00, 0x00, 0x00,  // LOAD_CONST_I32 pool[0]  (a)
            0x00, 0x01, 0x00,  // LOAD_CONST_I32 pool[1]  (1)
            0x28,              // MUL_I32
            0x10, 0x00, 0x00,  // STORE_VAR_I32 var[0]
            0x8C,              // RET_VOID
        ];
        let result = crate::common::run_and_read_i32(&bytecode, 1, &[a, 1]);
        prop_assert_eq!(result, a);
    }

    #[test]
    fn execute_when_sub_i32_self_then_zero(a in any::<i32>()) {
        #[rustfmt::skip]
        let bytecode: Vec<u8> = vec![
            0x00, 0x00, 0x00,  // LOAD_CONST_I32 pool[0]  (a)
            0x00, 0x00, 0x00,  // LOAD_CONST_I32 pool[0]  (a)
            0x24,              // SUB_I32
            0x10, 0x00, 0x00,  // STORE_VAR_I32 var[0]
            0x8C,              // RET_VOID
        ];
        let result = crate::common::run_and_read_i32(&bytecode, 1, &[a]);
        prop_assert_eq!(result, 0);
    }
}

// Cross-check the i32 arithmetic opcodes against plain Rust arithmetic over a
// wide range of operands. Inputs are constrained so the result cannot overflow
// i32, which keeps the oracle unambiguous (plain `a + b` / `a - b` / `a * b`)
// regardless of the VM's implementation-defined overflow behaviour. This
// complements the identity tests above, which only exercise `a op {0,1,a}`.
proptest! {
    #[test]
    fn execute_when_add_i32_no_overflow_then_matches_rust(
        a in -1_000_000_000_i32..=1_000_000_000,
        b in -1_000_000_000_i32..=1_000_000_000,
    ) {
        #[rustfmt::skip]
        let bytecode: Vec<u8> = vec![
            0x00, 0x00, 0x00,  // LOAD_CONST_I32 pool[0]  (a)
            0x00, 0x01, 0x00,  // LOAD_CONST_I32 pool[1]  (b)
            0x20,              // ADD_I32
            0x10, 0x00, 0x00,  // STORE_VAR_I32 var[0]
            0x8C,              // RET_VOID
        ];
        let result = crate::common::run_and_read_i32(&bytecode, 1, &[a, b]);
        prop_assert_eq!(result, a + b);
    }

    #[test]
    fn execute_when_sub_i32_no_overflow_then_matches_rust(
        a in -1_000_000_000_i32..=1_000_000_000,
        b in -1_000_000_000_i32..=1_000_000_000,
    ) {
        #[rustfmt::skip]
        let bytecode: Vec<u8> = vec![
            0x00, 0x00, 0x00,  // LOAD_CONST_I32 pool[0]  (a)
            0x00, 0x01, 0x00,  // LOAD_CONST_I32 pool[1]  (b)
            0x24,              // SUB_I32
            0x10, 0x00, 0x00,  // STORE_VAR_I32 var[0]
            0x8C,              // RET_VOID
        ];
        let result = crate::common::run_and_read_i32(&bytecode, 1, &[a, b]);
        prop_assert_eq!(result, a - b);
    }

    #[test]
    fn execute_when_mul_i32_no_overflow_then_matches_rust(
        // 46340^2 < i32::MAX, so the product always fits.
        a in -46_340_i32..=46_340,
        b in -46_340_i32..=46_340,
    ) {
        #[rustfmt::skip]
        let bytecode: Vec<u8> = vec![
            0x00, 0x00, 0x00,  // LOAD_CONST_I32 pool[0]  (a)
            0x00, 0x01, 0x00,  // LOAD_CONST_I32 pool[1]  (b)
            0x28,              // MUL_I32
            0x10, 0x00, 0x00,  // STORE_VAR_I32 var[0]
            0x8C,              // RET_VOID
        ];
        let result = crate::common::run_and_read_i32(&bytecode, 1, &[a, b]);
        prop_assert_eq!(result, a * b);
    }
}
