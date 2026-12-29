//! VM tests for `LOAD_INDIRECT` and `STORE_INDIRECT`: one value read or
//! written through a reference, after the check every access through a
//! reference makes against the variable the reference names
//! (`specs/design/pointer-memory-model.md`, "The check").

use crate::common::{freewheeling_task, load_and_start, program_instance, VmBuffers};
use ironplc_container::opcode;
use ironplc_container::reference::data_region_reference;
use ironplc_container::{
    CharWidth, Container, ContainerBuilder, FunctionId, HeldType, ObjectTable,
    ProgramInstanceEntry, RunObject, ScalarForm, SlotObject, ValueForm, VarIndex,
};
use ironplc_vm::error::Trap;
use rstest::rstest;
use spec_test_macro::spec_test;
use std::time::Duration;

/// Variable layout. The program instance under test owns `[0, 4)`: var[0]
/// is an `INT` the object table lists, var[1] a variable it does not list,
/// var[2] holds the reference the scan follows, and var[3] the value read
/// back. An idle second instance owns `[4, 5)`, whose variable the table
/// lists too.
const TARGET_VAR: u16 = 0;
const UNLISTED_VAR: u16 = 1;
const REF_VAR: u16 = 2;
const READ_VAR: u16 = 3;
const OTHER_INSTANCE_VAR: u16 = 4;
const NUM_VARIABLES: u16 = 5;

/// Data region layout: an array of two 32-bit values in 8-byte slots, then
/// a `STRING(10)`, both listed, then eight bytes that no listed run holds.
const ARRAY_OFFSET: u32 = 0;
const STRING_OFFSET: u32 = 16;
const UNLISTED_OFFSET: u32 = 32;
const DATA_BYTES: u32 = 40;

/// What the variable and the array's elements hold before the scan, and
/// what a store writes.
const INITIAL: i32 = 7;
const ELEMENTS: [i64; 2] = [11, 22];
const SEED: i32 = 42;

/// Function ids: the instance under test's init and scan, and the idle
/// instance's `RET_VOID`.
const INIT: u16 = 0;
const SCAN: u16 = 1;
const IDLE: u16 = 2;

const S16: u8 = 3;
const U16: u8 = 4;
const B32: u8 = 5;
const U8: u8 = 2;
const REFERENCE: u8 = 7;

fn le(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

/// The variables a reference can name: the `INT`, the other instance's
/// variable, the array and the string.
fn objects() -> ObjectTable {
    ObjectTable {
        held_types: vec![
            HeldType::Scalar(ScalarForm::S16),
            HeldType::Scalar(ScalarForm::B32),
            HeldType::Array {
                element: 1,
                count: 2,
                stride: 8,
            },
            HeldType::String {
                char_width: CharWidth::Narrow,
                max_length: 10,
            },
        ],
        slots: vec![
            SlotObject {
                var_index: VarIndex::new(TARGET_VAR),
                held_type: 0,
            },
            SlotObject {
                var_index: VarIndex::new(OTHER_INSTANCE_VAR),
                held_type: 0,
            },
        ],
        runs: vec![
            RunObject {
                data_offset: ARRAY_OFFSET,
                held_type: 2,
            },
            RunObject {
                data_offset: STRING_OFFSET,
                held_type: 3,
            },
        ],
    }
}

/// A scan that loads a value of the form `form` through the reference into
/// var[3].
fn load_scan(form: u8) -> Vec<u8> {
    #[rustfmt::skip]
    let scan = vec![
        opcode::LOAD_VAR_I64, le(REF_VAR)[0], le(REF_VAR)[1],
        opcode::LOAD_INDIRECT, form,
        opcode::STORE_VAR_I32, le(READ_VAR)[0], le(READ_VAR)[1],
        opcode::RET_VOID,
    ];
    scan
}

/// A scan that stores `SEED`, as a value of the form `form`, through the
/// reference.
fn store_scan(form: u8) -> Vec<u8> {
    #[rustfmt::skip]
    let scan = vec![
        opcode::LOAD_CONST_I32, 0x02, 0x00,
        opcode::LOAD_VAR_I64, le(REF_VAR)[0], le(REF_VAR)[1],
        opcode::STORE_INDIRECT, form,
        opcode::RET_VOID,
    ];
    scan
}

/// A container whose instance under test runs `scan` after an init that
/// stores `INITIAL` into var[0] and `reference` into var[2], beside the
/// idle second instance.
fn container(scan: &[u8], reference: u64) -> Container {
    #[rustfmt::skip]
    let init: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::STORE_VAR_I32, le(TARGET_VAR)[0], le(TARGET_VAR)[1],
        opcode::LOAD_CONST_I64, 0x01, 0x00,
        opcode::STORE_VAR_I64, le(REF_VAR)[0], le(REF_VAR)[1],
        opcode::RET_VOID,
    ];
    ContainerBuilder::new()
        .num_variables(NUM_VARIABLES)
        .data_region_bytes(DATA_BYTES)
        .add_i32_constant(INITIAL)
        .add_i64_constant(reference as i64)
        .add_i32_constant(SEED)
        .object_table(objects())
        .add_function(FunctionId::new(INIT), &init, 2, 4, 0)
        .add_function(FunctionId::new(SCAN), scan, 8, 4, 0)
        .add_function(FunctionId::new(IDLE), &[opcode::RET_VOID], 0, 1, 0)
        .add_task(freewheeling_task(0, 0, 0))
        .add_program_instance(ProgramInstanceEntry {
            init_function_id: FunctionId::new(INIT),
            ..program_instance(0, 0, SCAN, 0, 4)
        })
        .add_program_instance(ProgramInstanceEntry {
            init_function_id: FunctionId::new(IDLE),
            ..program_instance(1, 0, IDLE, OTHER_INSTANCE_VAR, 1)
        })
        .max_call_depth(1)
        .build()
}

/// The data region before the scan: the array's two elements, then the
/// string `'abc'`, then the bytes no run holds.
fn initial_data() -> Vec<u8> {
    let mut data = vec![0u8; DATA_BYTES as usize];
    data[0..8].copy_from_slice(&ELEMENTS[0].to_le_bytes());
    data[8..16].copy_from_slice(&ELEMENTS[1].to_le_bytes());
    let string = STRING_OFFSET as usize;
    data[string..string + 2].copy_from_slice(&10u16.to_le_bytes());
    data[string + 2..string + 4].copy_from_slice(&3u16.to_le_bytes());
    data[string + 4..string + 6].copy_from_slice(&1u16.to_le_bytes());
    data[string + 6..string + 9].copy_from_slice(b"abc");
    data[UNLISTED_OFFSET as usize..].copy_from_slice(&[0xEE; 8]);
    data
}

/// What one round leaves: the trap, if any, then var[0], var[3] and the
/// data region.
struct Outcome {
    trap: Option<Trap>,
    target: i32,
    read: i32,
    data: Vec<u8>,
}

/// Runs one round of `scan` with `reference` in var[2].
fn run(scan: &[u8], reference: u64) -> Outcome {
    let container = container(scan, reference);
    let mut bufs = VmBuffers::from_container(&container);
    bufs.data_region.copy_from_slice(&initial_data());
    let trap = {
        let mut vm = load_and_start(&container, &mut bufs).unwrap();
        vm.run_round(Duration::ZERO).err().map(|fault| fault.trap)
    };
    Outcome {
        trap,
        target: bufs.vars[usize::from(TARGET_VAR)].as_i32(),
        read: bufs.vars[usize::from(READ_VAR)].as_i32(),
        data: bufs.data_region.to_vec(),
    }
}

/// REQ-PMM-vm-001: a load through a reference to a variable in a slot
/// gives the variable's value, and a store writes it.
#[spec_test(REQ_PMM_vm_001)]
fn execute_when_indirect_of_listed_variable_then_reads_and_writes_it() {
    let loaded = run(&load_scan(S16), u64::from(TARGET_VAR));
    assert_eq!(loaded.trap, None);
    assert_eq!(loaded.read, INITIAL);

    let stored = run(&store_scan(S16), u64::from(TARGET_VAR));
    assert_eq!(stored.trap, None);
    assert_eq!(stored.target, SEED);
}

/// A load through a reference to an element of an array in the data region
/// gives that element, and a store writes it and no other.
#[test]
fn execute_when_indirect_of_listed_element_then_reads_and_writes_it() {
    let element = data_region_reference(ARRAY_OFFSET + 8);

    let loaded = run(&load_scan(B32), element);
    assert_eq!(loaded.trap, None);
    assert_eq!(i64::from(loaded.read), ELEMENTS[1]);

    let stored = run(&store_scan(B32), element);
    assert_eq!(stored.trap, None);
    let mut expected = initial_data();
    expected[8..16].copy_from_slice(&i64::from(SEED).to_le_bytes());
    assert_eq!(stored.data, expected);
}

/// REQ-PMM-vm-007: the null reference keeps its own trap.
#[spec_test(REQ_PMM_vm_007)]
fn execute_when_indirect_of_null_then_null_dereference() {
    assert_eq!(
        run(&load_scan(S16), u64::MAX).trap,
        Some(Trap::NullDereference)
    );
    assert_eq!(
        run(&store_scan(S16), u64::MAX).trap,
        Some(Trap::NullDereference)
    );
}

/// REQ-PMM-vm-002: a reference that names no variable on the object table
/// traps, and nothing is read or written: a variable the table does not
/// list, a byte no listed run holds, a value of neither form, and a listed
/// variable of another program instance.
#[spec_test(REQ_PMM_vm_002)]
#[rstest]
#[case::unlisted_variable(u64::from(UNLISTED_VAR))]
#[case::unlisted_byte(data_region_reference(UNLISTED_OFFSET))]
#[case::past_the_data_region(data_region_reference(DATA_BYTES))]
#[case::bit_above_the_tag(1 << 33)]
#[case::just_past_the_variable_indices(u64::from(u16::MAX) + 1)]
#[case::other_instance(u64::from(OTHER_INSTANCE_VAR))]
fn execute_when_indirect_names_no_variable_then_invalid_reference(#[case] reference: u64) {
    let loaded = run(&load_scan(S16), reference);
    assert_eq!(loaded.trap, Some(Trap::InvalidReference(reference)));
    assert_eq!(loaded.read, 0);

    let stored = run(&store_scan(S16), reference);
    assert_eq!(stored.trap, Some(Trap::InvalidReference(reference)));
    assert_eq!(stored.target, INITIAL);
    assert_eq!(stored.data, initial_data());
}

/// REQ-PMM-vm-003: an access that does not fit the variable the reference
/// names traps, and nothing is read or written: a value of another sign,
/// a reference where the variable holds a number, an element read as
/// another width, a byte inside an element, and a character of a string.
#[spec_test(REQ_PMM_vm_003)]
#[rstest]
#[case::another_sign(u64::from(TARGET_VAR), U16, 0)]
#[case::reference_where_a_number_is(u64::from(TARGET_VAR), REFERENCE, 0)]
#[case::element_as_another_width(data_region_reference(ARRAY_OFFSET), S16, 0)]
#[case::inside_an_element(data_region_reference(ARRAY_OFFSET + 4), B32, 4)]
#[case::character_of_a_string(data_region_reference(STRING_OFFSET + 6), U8, 6)]
fn execute_when_indirect_does_not_fit_then_access_does_not_fit(
    #[case] reference: u64,
    #[case] form: u8,
    #[case] offset: u32,
) {
    let misfit = Trap::AccessDoesNotFit { reference, offset };

    let loaded = run(&load_scan(form), reference);
    assert_eq!(loaded.trap, Some(misfit.clone()));
    assert_eq!(loaded.read, 0);

    let stored = run(&store_scan(form), reference);
    assert_eq!(stored.trap, Some(misfit));
    assert_eq!(stored.target, INITIAL);
    assert_eq!(stored.data, initial_data());
}

/// ADR-0089's confirmation: `STORE_INDIRECT` that follows a reference to a
/// string as a `BYTE` traps, and leaves the string as it was. Before the
/// check, the store wrote eight bytes over the string's header.
#[test]
fn execute_when_store_indirect_follows_reference_to_string_as_byte_then_string_unchanged() {
    let string = data_region_reference(STRING_OFFSET);

    let stored = run(&store_scan(U8), string);

    assert_eq!(
        stored.trap,
        Some(Trap::AccessDoesNotFit {
            reference: string,
            offset: 0,
        })
    );
    assert_eq!(stored.data, initial_data());
}

/// REQ-PMM-vm-008: a form byte that names no form traps, whatever the
/// reference.
#[spec_test(REQ_PMM_vm_008)]
fn execute_when_indirect_states_no_form_then_invalid_value_form() {
    let no_form = ValueForm::Reference.as_u8() + 1;

    assert_eq!(
        run(&load_scan(no_form), u64::from(TARGET_VAR)).trap,
        Some(Trap::InvalidValueForm(no_form))
    );
    let stored = run(&store_scan(no_form), u64::from(TARGET_VAR));
    assert_eq!(stored.trap, Some(Trap::InvalidValueForm(no_form)));
    assert_eq!(stored.target, INITIAL);
}

/// A container with no type section lists no variable, so every reference
/// names none.
#[test]
fn execute_when_indirect_and_no_object_table_then_invalid_reference() {
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_I64, 0x00, 0x00, // a reference to var[0]
        opcode::LOAD_INDIRECT, B32,
        opcode::RET_VOID,
    ];
    let mut container = crate::common::single_function_container_i64(&bytecode, 1, &[0]);
    container.type_section = None;
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = load_and_start(&container, &mut bufs).unwrap();

    let fault = vm.run_round(Duration::ZERO).unwrap_err();

    assert_eq!(fault.trap, Trap::InvalidReference(0));
}
