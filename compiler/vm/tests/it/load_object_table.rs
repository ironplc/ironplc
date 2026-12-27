//! Integration tests for the check of the object table that `Vm::load`
//! makes.
//!
//! The object table is the record of the variables a reference can name
//! (ADR-0089). It comes from disk, so `Vm::load` checks that it describes
//! storage the container has before any code runs.

use ironplc_container::{
    opcode, Container, HeldType, ObjectTable, ObjectTableDefect, RunObject, ScalarForm, SlotObject,
    TypeSection, VarIndex,
};
use ironplc_vm::error::Trap;
use ironplc_vm::Vm;
use spec_test_macro::spec_test;

use crate::common::{single_function_container, VmBuffers};

/// A container with two variables, a data region of 16 bytes, and the
/// object table `table`.
fn container_with(table: ObjectTable) -> Container {
    let mut container = single_function_container(&[opcode::RET_VOID], 2, &[]);
    container.header.data_region_bytes = 16;
    container.type_section = Some(TypeSection {
        object_table: table,
        ..Default::default()
    });
    container
}

/// What `Vm::load` rejects `container` with, if it does.
fn load_error(container: &Container) -> Option<Trap> {
    let mut buffers = VmBuffers::from_container(container);
    Vm::new().load(container, &mut buffers).err()
}

/// A table with one slot object, of a scalar, at the slot `var_index`.
fn slot_table(var_index: u16) -> ObjectTable {
    ObjectTable {
        held_types: vec![HeldType::Scalar(ScalarForm::B32)],
        slots: vec![SlotObject {
            var_index: VarIndex::new(var_index),
            held_type: 0,
        }],
        runs: vec![],
    }
}

/// A table with one run object, of a 16-byte array, at the byte
/// `data_offset`.
fn run_table(data_offset: u32) -> ObjectTable {
    ObjectTable {
        held_types: vec![
            HeldType::Scalar(ScalarForm::B32),
            HeldType::Array {
                element: 0,
                count: 2,
                stride: 8,
            },
        ],
        slots: vec![],
        runs: vec![RunObject {
            data_offset,
            held_type: 1,
        }],
    }
}

#[test]
fn load_when_object_table_fits_then_ok() {
    let table = ObjectTable {
        slots: slot_table(1).slots,
        ..run_table(0)
    };

    assert_eq!(load_error(&container_with(table)), None);
}

#[test]
fn load_when_object_table_empty_then_ok() {
    assert_eq!(load_error(&container_with(ObjectTable::default())), None);
}

/// REQ-CF-vm-001: A container whose object table has a defect is rejected
/// when it is loaded.
#[spec_test(REQ_CF_vm_001)]
fn load_when_object_table_names_storage_the_container_lacks_then_invalid_object_table() {
    assert_eq!(
        load_error(&container_with(slot_table(2))),
        Some(Trap::InvalidObjectTable(
            ObjectTableDefect::SlotOutOfRange {
                var_index: VarIndex::new(2)
            }
        ))
    );
    assert_eq!(
        load_error(&container_with(run_table(8))),
        Some(Trap::InvalidObjectTable(ObjectTableDefect::RunOutOfRange {
            data_offset: 8
        }))
    );
}

#[test]
fn load_when_object_table_held_type_names_itself_then_invalid_object_table() {
    let table = ObjectTable {
        held_types: vec![HeldType::Array {
            element: 0,
            count: 1,
            stride: 8,
        }],
        slots: vec![],
        runs: vec![],
    };

    assert_eq!(
        load_error(&container_with(table)),
        Some(Trap::InvalidObjectTable(ObjectTableDefect::TypeOrder {
            held_type: 0
        }))
    );
}
