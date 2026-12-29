//! VM tests for `LOAD_ARRAY_DEREF` and `STORE_ARRAY_DEREF`: an array element
//! read or written through the reference a variable holds, after the check
//! every access through a reference makes against the variable the
//! reference names (`specs/design/pointer-memory-model.md`, "The check").

use crate::common::{freewheeling_task, load_and_start, program_instance, VmBuffers};
use ironplc_container::opcode;
use ironplc_container::reference::data_region_reference;
use ironplc_container::{
    Container, ContainerBuilder, FunctionId, HeldType, ObjectTable, ProgramInstanceEntry,
    RunObject, ScalarForm, SlotObject, VarIndex,
};
use ironplc_vm::error::Trap;
use rstest::rstest;
use spec_test_macro::spec_test;
use std::time::Duration;

/// Variable layout. The program instance under test owns `[0, 4)`: var[0]
/// holds the array's data offset, var[1] the reference the scan follows,
/// var[2] the element read back, and var[3] is the frame of the function
/// the call test's scan calls. An idle second instance owns `[4, 5)`, so a
/// reference to var[4] names another instance's variable. The object table
/// lists var[0], the array, and var[4]; it does not list var[2].
const ARRAY_VAR: u16 = 0;
const REF_VAR: u16 = 1;
const READ_VAR: u16 = 2;
const CALLEE_FRAME: u16 = 3;
const OTHER_INSTANCE_VAR: u16 = 4;
const NUM_VARIABLES: u16 = 5;

/// The array: four 8-byte slots at data offset 0, descriptor 0. The object
/// table lists it as four 32-bit values, by its slot and by its run.
const ELEMENTS: u32 = 4;
/// Descriptor 1 is of an array of six elements, two more than the array
/// has: the bounds of a reference's type that is longer than the variable.
const LONGER: u32 = 6;
/// The forms an access states: the elements' own, and another.
const B32: u8 = 5;
const S16: u8 = 3;
/// The element the scans read and write.
const INDEX: i32 = 1;
/// The value the scans store in it.
const SEED: i32 = 42;

/// The constant pool: the array's offset, the reference, `INDEX` and
/// `SEED`, as little-endian pool indices.
const OFFSET_CONST: [u8; 2] = [0x00, 0x00];
const REF_CONST: [u8; 2] = [0x01, 0x00];
const INDEX_CONST: [u8; 2] = [0x02, 0x00];
const SEED_CONST: [u8; 2] = [0x03, 0x00];
const PAST_CONST: [u8; 2] = [0x04, 0x00];
const MOVED_CONST: [u8; 2] = [0x05, 0x00];
const LAST_CONST: [u8; 2] = [0x06, 0x00];
/// An index the longer descriptor allows and the array does not have.
const PAST_THE_ARRAY: i32 = 4;
/// A byte of the array's run that is not where the run starts.
const MOVED: i32 = 8;
/// The array's last element. Counted from `MOVED`, it is the 8 bytes after
/// the array.
const LAST: i32 = ELEMENTS as i32 - 1;

/// Function ids: the instance under test's init and scan, the idle
/// instance's `RET_VOID`, and the function the call test's scan calls.
const INIT: u16 = 0;
const SCAN: u16 = 1;
const IDLE: u16 = 2;
const CALLEE: u16 = 3;

fn le(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

/// A scan that seeds element `INDEX` directly, then reads it back through
/// the reference with `LOAD_ARRAY_DEREF` into var[2].
fn load_scan() -> Vec<u8> {
    load_scan_as(INDEX_CONST, 0, B32)
}

/// A scan that writes element `INDEX` through the reference with
/// `STORE_ARRAY_DEREF`, then reads it back directly into var[2].
fn store_scan() -> Vec<u8> {
    store_scan_as(INDEX_CONST, 0, B32)
}

/// As [`load_scan`], reading through the reference the element at the
/// index the constant `index` holds, by the descriptor `desc`, as a value
/// of the form `form`.
fn load_scan_as(index: [u8; 2], desc: u8, form: u8) -> Vec<u8> {
    #[rustfmt::skip]
    let scan = vec![
        opcode::LOAD_CONST_I32, SEED_CONST[0], SEED_CONST[1],
        opcode::LOAD_CONST_I32, INDEX_CONST[0], INDEX_CONST[1],
        opcode::STORE_ARRAY, le(ARRAY_VAR)[0], le(ARRAY_VAR)[1], 0x00, 0x00,
        opcode::LOAD_CONST_I32, index[0], index[1],
        opcode::LOAD_ARRAY_DEREF, le(REF_VAR)[0], le(REF_VAR)[1], desc, 0x00, form,
        opcode::STORE_VAR_I32, le(READ_VAR)[0], le(READ_VAR)[1],
        opcode::RET_VOID,
    ];
    scan
}

/// As [`store_scan`], writing through the reference the element at the
/// index the constant `index` holds, by the descriptor `desc`, as a value
/// of the form `form`.
fn store_scan_as(index: [u8; 2], desc: u8, form: u8) -> Vec<u8> {
    #[rustfmt::skip]
    let scan = vec![
        opcode::LOAD_CONST_I32, SEED_CONST[0], SEED_CONST[1],
        opcode::LOAD_CONST_I32, index[0], index[1],
        opcode::STORE_ARRAY_DEREF, le(REF_VAR)[0], le(REF_VAR)[1], desc, 0x00, form,
        opcode::LOAD_CONST_I32, INDEX_CONST[0], INDEX_CONST[1],
        opcode::LOAD_ARRAY, le(ARRAY_VAR)[0], le(ARRAY_VAR)[1], 0x00, 0x00,
        opcode::STORE_VAR_I32, le(READ_VAR)[0], le(READ_VAR)[1],
        opcode::RET_VOID,
    ];
    scan
}

/// The variables a reference can name: the array, by the slot that holds
/// its offset and by its run, and the other instance's variable.
fn objects() -> ObjectTable {
    ObjectTable {
        held_types: vec![
            HeldType::Scalar(ScalarForm::B32),
            HeldType::Array {
                element: 0,
                count: ELEMENTS,
                stride: 8,
            },
        ],
        slots: vec![
            SlotObject {
                var_index: VarIndex::new(ARRAY_VAR),
                held_type: 1,
            },
            SlotObject {
                var_index: VarIndex::new(OTHER_INSTANCE_VAR),
                held_type: 1,
            },
        ],
        runs: vec![RunObject {
            data_offset: 0,
            held_type: 1,
        }],
    }
}

/// A scan that seeds element `INDEX` directly, then calls `CALLEE` with the
/// reference as its argument and stores what it returns into var[2].
fn call_scan() -> Vec<u8> {
    #[rustfmt::skip]
    let scan = vec![
        opcode::LOAD_CONST_I32, SEED_CONST[0], SEED_CONST[1],
        opcode::LOAD_CONST_I32, INDEX_CONST[0], INDEX_CONST[1],
        opcode::STORE_ARRAY, le(ARRAY_VAR)[0], le(ARRAY_VAR)[1], 0x00, 0x00,
        opcode::LOAD_VAR_I64, le(REF_VAR)[0], le(REF_VAR)[1],
        opcode::CALL, le(CALLEE)[0], le(CALLEE)[1], le(CALLEE_FRAME)[0], le(CALLEE_FRAME)[1],
        opcode::STORE_VAR_I32, le(READ_VAR)[0], le(READ_VAR)[1],
        opcode::RET_VOID,
    ];
    scan
}

/// The function `call_scan` calls: its one parameter, the reference, lands
/// in its frame at var[3], and it returns element `INDEX` of the array the
/// reference refers to. Its own scope is `[3, 4)`, which does not cover the
/// array's var[0].
fn callee() -> Vec<u8> {
    #[rustfmt::skip]
    let body = vec![
        opcode::LOAD_CONST_I32, INDEX_CONST[0], INDEX_CONST[1],
        opcode::LOAD_ARRAY_DEREF, le(CALLEE_FRAME)[0], le(CALLEE_FRAME)[1], 0x00, 0x00, B32,
        opcode::RET,
    ];
    body
}

/// A container whose instance under test runs `scan` after an init that
/// stores the array's offset into var[0] and `reference` into var[1],
/// beside the idle second instance.
fn deref_container(scan: &[u8], reference: u64) -> Container {
    #[rustfmt::skip]
    let init: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, OFFSET_CONST[0], OFFSET_CONST[1],
        opcode::STORE_VAR_I32, le(ARRAY_VAR)[0], le(ARRAY_VAR)[1],
        opcode::LOAD_CONST_I64, REF_CONST[0], REF_CONST[1],
        opcode::STORE_VAR_I64, le(REF_VAR)[0], le(REF_VAR)[1],
        opcode::RET_VOID,
    ];
    // The data region holds the array and, after it, eight bytes that no
    // listed run holds.
    let mut builder = ContainerBuilder::new()
        .num_variables(NUM_VARIABLES)
        .data_region_bytes(ELEMENTS * 8 + 8)
        .add_i32_constant(0)
        .add_i64_constant(reference as i64)
        .add_i32_constant(INDEX)
        .add_i32_constant(SEED)
        .add_i32_constant(PAST_THE_ARRAY)
        .add_i32_constant(MOVED)
        .add_i32_constant(LAST)
        .object_table(objects());
    assert_eq!(builder.add_array_descriptor(0, ELEMENTS, 0), 0);
    assert_eq!(builder.add_array_descriptor(0, LONGER, 0), 1);
    builder
        .add_function(FunctionId::new(INIT), &init, 2, 4, 0)
        .add_function(FunctionId::new(SCAN), scan, 8, 4, 0)
        .add_function(FunctionId::new(IDLE), &[opcode::RET_VOID], 0, 1, 0)
        .add_function(FunctionId::new(CALLEE), &callee(), 4, 1, 1)
        .add_task(freewheeling_task(0, 0, 0))
        .add_program_instance(ProgramInstanceEntry {
            init_function_id: FunctionId::new(INIT),
            ..program_instance(0, 0, SCAN, 0, 4)
        })
        .add_program_instance(ProgramInstanceEntry {
            init_function_id: FunctionId::new(IDLE),
            ..program_instance(1, 0, IDLE, OTHER_INSTANCE_VAR, 1)
        })
        .max_call_depth(2)
        .build()
}

/// Runs one round, returning var[2] or the trap.
fn run(container: &Container) -> Result<i32, Trap> {
    let mut bufs = VmBuffers::from_container(container);
    let mut vm = load_and_start(container, &mut bufs).unwrap();
    match vm.run_round(Duration::ZERO) {
        Ok(_) => Ok(vm.read_variable(VarIndex::new(READ_VAR)).unwrap()),
        Err(fault) => Err(fault.trap),
    }
}

/// REQ-PMM-vm-004: a reference to the array's variable, and one to its
/// first byte, both reach the element, read or written.
#[spec_test(REQ_PMM_vm_004)]
#[rstest]
#[case::load(load_scan())]
#[case::store(store_scan())]
fn execute_when_array_deref_of_listed_array_then_reaches_referenced_element(
    #[case] scan: Vec<u8>,
    #[values(u64::from(ARRAY_VAR), data_region_reference(0))] reference: u64,
) {
    assert_eq!(run(&deref_container(&scan, reference)), Ok(SEED));
}

/// A reference to an element reaches the elements from it on, counted
/// from that element: index 0 through a reference to element `INDEX` is
/// element `INDEX`.
#[rstest]
#[case::load(load_scan_as(OFFSET_CONST, 0, B32))]
#[case::store(store_scan_as(OFFSET_CONST, 0, B32))]
fn execute_when_array_deref_of_element_reference_then_counts_from_that_element(
    #[case] scan: Vec<u8>,
) {
    let element = data_region_reference(INDEX as u32 * 8);

    assert_eq!(run(&deref_container(&scan, element)), Ok(SEED));
}

/// REQ-PMM-vm-009: the slot of an array holds the offset of its run, and
/// the VM does not take the slot's word for it. A slot that holds another
/// offset, here one inside the array's own run, leads to no variable, so
/// an element past the end of the array is neither read nor written.
#[spec_test(REQ_PMM_vm_009)]
#[rstest]
#[case::load(opcode::LOAD_ARRAY_DEREF)]
#[case::store(opcode::STORE_ARRAY_DEREF)]
fn execute_when_array_deref_of_slot_that_holds_no_listed_run_then_invalid_reference(
    #[case] deref: u8,
) {
    // The last element counted from the moved offset is past the array.
    #[rustfmt::skip]
    let scan = vec![
        opcode::LOAD_CONST_I32, MOVED_CONST[0], MOVED_CONST[1],
        opcode::STORE_VAR_I32, le(ARRAY_VAR)[0], le(ARRAY_VAR)[1],
        opcode::LOAD_CONST_I32, SEED_CONST[0], SEED_CONST[1],
        opcode::LOAD_CONST_I32, SEED_CONST[0], SEED_CONST[1],
        opcode::LOAD_CONST_I32, LAST_CONST[0], LAST_CONST[1],
        deref, le(REF_VAR)[0], le(REF_VAR)[1], 0x00, 0x00, B32,
        opcode::RET_VOID,
    ];
    let container = deref_container(&scan, u64::from(ARRAY_VAR));
    let mut bufs = VmBuffers::from_container(&container);
    let trap = {
        let mut vm = load_and_start(&container, &mut bufs).unwrap();
        vm.run_round(Duration::ZERO).unwrap_err().trap
    };

    assert_eq!(trap, Trap::InvalidReference(u64::from(ARRAY_VAR)));
    assert!(bufs.data_region.iter().all(|byte| *byte == 0));
}

#[rstest]
#[case::load(load_scan())]
#[case::store(store_scan())]
fn execute_when_array_deref_of_null_then_null_dereference(#[case] scan: Vec<u8>) {
    assert_eq!(
        run(&deref_container(&scan, u64::MAX)),
        Err(Trap::NullDereference)
    );
}

/// A reference that names no variable on the object table traps: a
/// variable the table does not list, a byte no listed run holds, a value
/// of neither form, and a listed variable of another program instance,
/// whose slot is not read as the array's offset.
#[rstest]
#[case::load(load_scan())]
#[case::store(store_scan())]
fn execute_when_array_deref_names_no_variable_then_invalid_reference(
    #[case] scan: Vec<u8>,
    #[values(
        u64::from(READ_VAR),
        data_region_reference(ELEMENTS * 8),
        1 << 33,
        u64::from(u16::MAX) + 1,
        u64::from(OTHER_INSTANCE_VAR)
    )]
    reference: u64,
) {
    assert_eq!(
        run(&deref_container(&scan, reference)),
        Err(Trap::InvalidReference(reference))
    );
}

/// An index the instruction's descriptor does not allow traps as an index
/// out of bounds, before the element is compared with the variable.
#[rstest]
#[case::load(load_scan_as(PAST_CONST, 0, B32))]
#[case::store(store_scan_as(PAST_CONST, 0, B32))]
fn execute_when_array_deref_index_past_descriptor_then_out_of_bounds(#[case] scan: Vec<u8>) {
    assert_eq!(
        run(&deref_container(&scan, u64::from(ARRAY_VAR))),
        Err(Trap::ArrayIndexOutOfBounds {
            var_index: VarIndex::new(ARRAY_VAR),
            index: PAST_THE_ARRAY,
            total_elements: ELEMENTS,
        })
    );
}

/// An element that does not fit the variable traps: one the descriptor
/// allows and the array does not have, one read as another form, and one
/// that starts inside an element.
#[rstest]
#[case::past_the_array(PAST_CONST, 1, B32, u64::from(ARRAY_VAR), 32)]
#[case::another_form(INDEX_CONST, 0, S16, u64::from(ARRAY_VAR), 8)]
#[case::inside_an_element(INDEX_CONST, 0, B32, data_region_reference(4), 12)]
fn execute_when_array_deref_does_not_fit_then_access_does_not_fit(
    #[case] index: [u8; 2],
    #[case] desc: u8,
    #[case] form: u8,
    #[case] reference: u64,
    #[case] offset: u32,
) {
    let misfit = Trap::AccessDoesNotFit { reference, offset };

    assert_eq!(
        run(&deref_container(
            &load_scan_as(index, desc, form),
            reference
        )),
        Err(misfit.clone())
    );
    assert_eq!(
        run(&deref_container(
            &store_scan_as(index, desc, form),
            reference
        )),
        Err(misfit)
    );
}

/// The target is checked against the program instance's scope, not the
/// frame's: a function reads the caller's array through the reference it
/// was passed, though the array's variable lies outside its own frame.
#[test]
fn execute_when_array_deref_in_callee_refers_to_caller_frame_then_reaches_element() {
    assert_eq!(
        run(&deref_container(&call_scan(), u64::from(ARRAY_VAR))),
        Ok(SEED)
    );
}
