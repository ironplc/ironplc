//! VM tests for `COPY_REGION_DEREF` over a variable that holds a string.
//!
//! The copy writes the string's header, and every later store to the string
//! goes by that header. So the bytes it brings must be the header of a
//! string the object table records for the variable
//! (`specs/design/pointer-memory-model.md`, "The check").

use crate::common::VmBuffers;
use ironplc_container::opcode;
use ironplc_container::reference::data_region_reference;
use ironplc_container::{
    CharWidth, Container, ContainerBuilder, FunctionId, HeldField, HeldType, ObjectTable,
    RunObject, ScalarForm, SlotObject, VarIndex,
};
use ironplc_vm::error::Trap;
use rstest::rstest;
use spec_test_macro::spec_test;
use std::time::Duration;

/// The capacity of the string the destination holds.
const CAPACITY: u16 = 5;
/// The destination: a structure of a `STRING[5]`, in two 8-byte slots, and
/// a 32-bit value after it.
const SIZE: usize = 24;
const NUMBER: usize = 16;
/// Where the source is in the data region, and the bytes after the
/// destination that no variable holds.
const SOURCE: usize = 32;

/// The variables a reference can name: the structure, by the slot that
/// holds its offset and by its run.
fn objects() -> ObjectTable {
    ObjectTable {
        held_types: vec![
            HeldType::String {
                char_width: CharWidth::Narrow,
                max_length: CAPACITY,
            },
            HeldType::Scalar(ScalarForm::B32),
            HeldType::Structure {
                size: SIZE as u32,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: 0,
                    },
                    HeldField {
                        offset: NUMBER as u32,
                        held_type: 1,
                    },
                ],
            },
        ],
        slots: vec![SlotObject {
            var_index: VarIndex::new(0),
            held_type: 2,
        }],
        runs: vec![RunObject {
            data_offset: 0,
            held_type: 2,
        }],
    }
}

/// A container whose scan copies the three slots at [`SOURCE`] over what
/// the reference `reference` in variable 1 refers to. Variable 0 holds the
/// destination's offset.
fn copy_container(reference: u64) -> Container {
    #[rustfmt::skip]
    let init: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x00, 0x00,
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::LOAD_CONST_I64, 0x01, 0x00,
        opcode::STORE_VAR_I64, 0x01, 0x00,
        opcode::RET_VOID,
    ];
    #[rustfmt::skip]
    let scan: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x02, 0x00,
        opcode::COPY_REGION_DEREF, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    let mut builder = ContainerBuilder::new()
        .num_variables(2)
        .data_region_bytes(64)
        .add_i32_constant(0)
        .add_i64_constant(reference as i64)
        .add_i32_constant(SOURCE as i32)
        .object_table(objects());
    assert_eq!(builder.add_array_descriptor(0, 3, 0), 0);
    builder
        .add_function(FunctionId::new(0), &init, 1, 2, 0)
        .add_function(FunctionId::new(1), &scan, 2, 2, 0)
        .init_function_id(FunctionId::new(0))
        .entry_function_id(FunctionId::new(1))
        .max_call_depth(1)
        .build()
}

/// Writes at `offset` the header of a string of the capacity `max_length`
/// and the length `length`, whose code units are `char_width` bytes wide.
fn write_header(data: &mut [u8], offset: usize, max_length: u16, length: u16, char_width: u16) {
    data[offset..offset + 2].copy_from_slice(&max_length.to_le_bytes());
    data[offset + 2..offset + 4].copy_from_slice(&length.to_le_bytes());
    data[offset + 4..offset + 6].copy_from_slice(&char_width.to_le_bytes());
}

/// The data region before the scan: the destination holds `'xy'` and 7,
/// the bytes after it are `0xEE`, and the source holds a string with the
/// header given and the characters `'abcde'`, and 9.
fn data(max_length: u16, length: u16, char_width: u16) -> Vec<u8> {
    let mut data = vec![0u8; 64];
    write_header(&mut data, 0, CAPACITY, 2, 1);
    data[6..8].copy_from_slice(b"xy");
    data[NUMBER] = 7;
    data[SIZE..SOURCE].fill(0xEE);
    write_header(&mut data, SOURCE, max_length, length, char_width);
    data[SOURCE + 6..SOURCE + 11].copy_from_slice(b"abcde");
    data[SOURCE + NUMBER] = 9;
    data
}

/// What one round traps with, and the data region it leaves.
fn run(reference: u64, data: &[u8]) -> (Option<Trap>, Vec<u8>) {
    let container = copy_container(reference);
    let mut bufs = VmBuffers::from_container(&container);
    bufs.data_region.copy_from_slice(data);
    let trap = {
        let mut vm = crate::common::load_and_start(&container, &mut bufs).unwrap();
        vm.run_round(Duration::ZERO).err().map(|fault| fault.trap)
    };
    (trap, bufs.data_region.to_vec())
}

/// A source that holds a string of the destination's encoding and
/// capacity is copied, header and all.
#[rstest]
#[case::data_region_reference(data_region_reference(0))]
#[case::variable_reference(0)]
fn execute_when_copy_region_deref_brings_string_of_same_shape_then_copied(#[case] reference: u64) {
    let before = data(CAPACITY, 3, 1);

    let (trap, after) = run(reference, &before);

    assert_eq!(trap, None);
    assert_eq!(&after[..SIZE], &before[SOURCE..SOURCE + SIZE]);
    assert_eq!(&after[SIZE..], &before[SIZE..]);
}

/// REQ-PMM-vm-011: bytes that are not the header of a string of the
/// destination's encoding and capacity are not copied over its string,
/// because a later store to the string would go by them: a larger
/// capacity, a smaller one, another encoding, none, and a length past the
/// capacity.
#[spec_test(REQ_PMM_vm_011)]
#[rstest]
#[case::larger_capacity(40, 3, 1)]
#[case::smaller_capacity(3, 3, 1)]
#[case::wide(CAPACITY, 3, 2)]
#[case::no_encoding(CAPACITY, 3, 0)]
#[case::narrow_in_the_low_byte_only(CAPACITY, 3, 0x0101)]
#[case::longer_than_capacity(CAPACITY, 6, 1)]
fn execute_when_copy_region_deref_brings_other_string_header_then_access_does_not_fit(
    #[case] max_length: u16,
    #[case] length: u16,
    #[case] char_width: u16,
    #[values(data_region_reference(0), 0)] reference: u64,
) {
    let before = data(max_length, length, char_width);

    let (trap, after) = run(reference, &before);

    assert_eq!(
        trap,
        Some(Trap::AccessDoesNotFit {
            reference,
            offset: 0
        })
    );
    assert_eq!(after, before);
}

/// A copy over the number alone brings no string, whatever the source
/// holds.
#[test]
fn execute_when_copy_region_deref_covers_no_string_then_copied() {
    let reference = data_region_reference(NUMBER as u32);
    let container = {
        // One slot, from the source's number.
        #[rustfmt::skip]
        let scan: Vec<u8> = vec![
            opcode::LOAD_CONST_I32, 0x00, 0x00,
            opcode::COPY_REGION_DEREF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            opcode::RET_VOID,
        ];
        #[rustfmt::skip]
        let init: Vec<u8> = vec![
            opcode::LOAD_CONST_I64, 0x01, 0x00,
            opcode::STORE_VAR_I64, 0x00, 0x00,
            opcode::RET_VOID,
        ];
        let mut builder = ContainerBuilder::new()
            .num_variables(1)
            .data_region_bytes(64)
            .add_i32_constant((SOURCE + NUMBER) as i32)
            .add_i64_constant(reference as i64)
            .object_table(ObjectTable {
                slots: vec![],
                ..objects()
            });
        assert_eq!(builder.add_array_descriptor(0, 1, 0), 0);
        builder
            .add_function(FunctionId::new(0), &init, 1, 1, 0)
            .add_function(FunctionId::new(1), &scan, 2, 1, 0)
            .init_function_id(FunctionId::new(0))
            .entry_function_id(FunctionId::new(1))
            .max_call_depth(1)
            .build()
    };
    let before = data(40, 9, 2);
    let mut bufs = VmBuffers::from_container(&container);
    bufs.data_region.copy_from_slice(&before);
    {
        let mut vm = crate::common::load_and_start(&container, &mut bufs).unwrap();
        vm.run_round(Duration::ZERO).unwrap();
    }

    assert_eq!(bufs.data_region[NUMBER], 9);
    assert_eq!(&bufs.data_region[..NUMBER], &before[..NUMBER]);
}

/// A source whose string header would lie past the data region traps as
/// an access outside the data region, as the copy itself does: the check
/// of the header reads nothing past the data region.
#[test]
fn execute_when_copy_region_deref_source_past_data_region_then_out_of_bounds() {
    let reference = data_region_reference(0);
    let container = {
        #[rustfmt::skip]
        let init: Vec<u8> = vec![
            opcode::LOAD_CONST_I64, 0x01, 0x00,
            opcode::STORE_VAR_I64, 0x00, 0x00,
            opcode::RET_VOID,
        ];
        #[rustfmt::skip]
        let scan: Vec<u8> = vec![
            opcode::LOAD_CONST_I32, 0x00, 0x00,
            opcode::COPY_REGION_DEREF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            opcode::RET_VOID,
        ];
        let mut builder = ContainerBuilder::new()
            .num_variables(1)
            .data_region_bytes(64)
            .add_i32_constant(60)
            .add_i64_constant(reference as i64)
            .object_table(ObjectTable {
                slots: vec![],
                ..objects()
            });
        assert_eq!(builder.add_array_descriptor(0, 3, 0), 0);
        builder
            .add_function(FunctionId::new(0), &init, 1, 1, 0)
            .add_function(FunctionId::new(1), &scan, 2, 1, 0)
            .init_function_id(FunctionId::new(0))
            .entry_function_id(FunctionId::new(1))
            .max_call_depth(1)
            .build()
    };
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = crate::common::load_and_start(&container, &mut bufs).unwrap();

    assert_eq!(
        vm.run_round(Duration::ZERO).unwrap_err().trap,
        Trap::DataRegionOutOfBounds(60)
    );
}
