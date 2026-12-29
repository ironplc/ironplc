//! Tests for the task names sub-table, debug section Tag 13.
//!
//! Each test is the conformance test of a container-owned requirement of
//! the TASK_NAME sub-table (`REQ-CF-container-040` to `042`). See
//! `specs/design/bytecode-container-format.md`, Tag 13.

use std::io::Cursor;
use std::string::String;
use std::vec;
use std::vec::Vec;

use spec_test_macro::spec_test;

use crate::debug_section::{DebugSection, FuncNameEntry, TaskNameEntry};
use crate::debug_section_bytes::{payload, section_bytes, written};
use crate::id_types::FunctionId;

/// Tag 13, `TASK_NAME`.
const TAG_TASK_NAME: u16 = 13;

fn task_name(task_index: u16, name: &str) -> TaskNameEntry {
    TaskNameEntry {
        task_index,
        name: String::from(name),
    }
}

fn section_with(task_names: Vec<TaskNameEntry>) -> DebugSection {
    DebugSection {
        task_names,
        ..DebugSection::default()
    }
}

fn read(bytes: &[u8]) -> DebugSection {
    DebugSection::read_from(&mut Cursor::new(bytes)).unwrap()
}

#[spec_test(REQ_CF_container_040)]
fn write_to_when_task_names_then_payload_is_count_then_entries() {
    let section = section_with(vec![task_name(0, "fast"), task_name(1, "slow")]);

    let bytes = written(&section);

    let payload = payload(&bytes, TAG_TASK_NAME).unwrap();
    assert_eq!(&payload[0..2], &2u16.to_le_bytes());
    assert_eq!(payload.len(), 2 + (2 + 1 + 4) * 2);
    assert_eq!(read(&bytes).task_names, section.task_names);
}

#[spec_test(REQ_CF_container_041)]
fn write_to_when_task_name_then_entry_is_index_length_and_utf8_name() {
    let section = section_with(vec![task_name(7, "Größe")]);

    let bytes = written(&section);

    let payload = payload(&bytes, TAG_TASK_NAME).unwrap();
    let name = "Größe".as_bytes();
    let mut expected = vec![1, 0, 7, 0, name.len() as u8];
    expected.extend_from_slice(name);
    assert_eq!(payload, &expected[..]);
}

#[spec_test(REQ_CF_container_041)]
fn read_from_when_task_name_payload_then_entries_decode() {
    let mut payload = vec![2, 0];
    payload.extend_from_slice(&[3, 0, 4]);
    payload.extend_from_slice(b"main");
    payload.extend_from_slice(&[0, 0, 1]);
    payload.extend_from_slice(b"t");
    let bytes = section_bytes(&[(TAG_TASK_NAME, payload)]);

    assert_eq!(
        read(&bytes).task_names,
        vec![task_name(3, "main"), task_name(0, "t")]
    );
}

#[spec_test(REQ_CF_container_042)]
fn write_to_when_no_task_names_then_no_tag_13_and_reads_back_none() {
    let section = DebugSection {
        func_names: vec![FuncNameEntry {
            function_id: FunctionId::SCAN,
            name: String::from("main"),
        }],
        ..DebugSection::default()
    };

    let bytes = written(&section);

    assert_eq!(payload(&bytes, TAG_TASK_NAME), None);
    assert!(read(&bytes).task_names.is_empty());
}

#[test]
fn build_when_task_name_added_then_debug_section_records_it() {
    let container = crate::builder::ContainerBuilder::new()
        .add_task_name(task_name(0, "fast"))
        .build();

    let debug = container.debug_section.unwrap();
    assert_eq!(debug.task_names, vec![task_name(0, "fast")]);
}

#[test]
fn task_name_when_entries_repeat_an_index_then_first_wins() {
    let section = section_with(vec![
        task_name(1, "Slow"),
        task_name(0, "Fast"),
        task_name(0, "Shadowed"),
    ]);

    assert_eq!(section.task_name(0), Some("Fast"));
    assert_eq!(section.task_name(1), Some("Slow"));
    assert_eq!(section.task_name(2), None);
}

#[test]
fn container_task_name_when_task_id_named_then_finds_it_by_task_table_position() {
    use crate::id_types::TaskId;
    use crate::test_support::freewheeling_task;

    // Task ids differ from positions, so a lookup by id that skipped the
    // task table would find the wrong entry.
    let container = crate::builder::ContainerBuilder::new()
        .add_task(freewheeling_task(7, 0, 0))
        .add_task(freewheeling_task(3, 1, 0))
        .add_task_name(task_name(1, "Second"))
        .build();

    assert_eq!(container.task_name(TaskId::new(3)), Some("Second"));
    assert_eq!(container.task_name(TaskId::new(7)), None);
    assert_eq!(container.task_name(TaskId::new(1)), None);
}

#[test]
fn container_task_name_when_no_debug_section_then_none() {
    use crate::id_types::TaskId;
    use crate::test_support::freewheeling_task;

    let container = crate::builder::ContainerBuilder::new()
        .add_task(freewheeling_task(0, 0, 0))
        .build();

    assert!(container.debug_section.is_none());
    assert_eq!(container.task_name(TaskId::new(0)), None);
}
