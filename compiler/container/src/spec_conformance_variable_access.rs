//! Spec conformance tests for the read-only variables sub-table, debug
//! section Tag 11 (container-owned requirements of value-level variable
//! access).
//!
//! Each test is annotated with `#[spec_test(REQ_VA_container_NNN)]`, which
//! adds `#[test]` and references a build-script-generated constant so the
//! test fails to compile if the requirement is removed from the spec. The
//! `all_spec_requirements_have_tests` meta-test in `spec_conformance` asserts
//! every container-owned requirement has a test.
//!
//! See `specs/design/vm-variable-access.md` §3.1.

use std::io::Cursor;
use std::vec;
use std::vec::Vec;

use spec_test_macro::spec_test;

use crate::builder::ContainerBuilder;
use crate::debug_section::{read_only_reason, DebugSection, ReadOnlyVarEntry, VarNameEntry};
use crate::id_types::{FunctionId, VarIndex};

/// Tag 11, `READ_ONLY_VAR`.
const TAG_READ_ONLY_VAR: u16 = 11;

/// A section that records `entries` as its read-only variables and nothing
/// else.
fn section_with(entries: Vec<ReadOnlyVarEntry>) -> DebugSection {
    DebugSection {
        read_only_vars: Some(entries),
        ..DebugSection::default()
    }
}

fn entry(var_index: u16, reason: u8) -> ReadOnlyVarEntry {
    ReadOnlyVarEntry {
        var_index: VarIndex::new(var_index),
        reason,
    }
}

/// The bytes `section` writes.
fn written(section: &DebugSection) -> Vec<u8> {
    let mut bytes = Vec::new();
    section.write_to(&mut bytes).unwrap();
    assert_eq!(section.section_size(), bytes.len() as u32);
    bytes
}

/// The payload of the sub-table `tag` in the debug section `bytes`, found
/// through the directory; `None` when the directory does not list it.
fn payload(bytes: &[u8], tag: u16) -> Option<&[u8]> {
    let count = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
    let mut offset = 2 + 8 * count;
    for index in 0..count {
        let entry = &bytes[2 + 8 * index..2 + 8 * (index + 1)];
        let size = u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]) as usize;
        if u16::from_le_bytes([entry[0], entry[1]]) == tag {
            return Some(&bytes[offset..offset + size]);
        }
        offset += size;
    }
    None
}

/// REQ-VA-container-010: the payload starts with the number of entries, a
/// u16.
#[spec_test(REQ_VA_container_010)]
fn container_spec_req_va_010_payload_starts_with_entry_count() {
    let section = section_with(vec![
        entry(0, read_only_reason::CONSTANT),
        entry(3, read_only_reason::MAINTAINED_BY_VM),
    ]);

    let bytes = written(&section);

    let payload = payload(&bytes, TAG_READ_ONLY_VAR).unwrap();
    assert_eq!(&payload[0..2], &2u16.to_le_bytes());
}

/// REQ-VA-container-011: the entries follow the count, 4 bytes each.
#[spec_test(REQ_VA_container_011)]
fn container_spec_req_va_011_entries_are_four_bytes_each() {
    let section = section_with(vec![
        entry(0, read_only_reason::CONSTANT),
        entry(1, read_only_reason::CONSTANT),
        entry(2, read_only_reason::MAINTAINED_BY_VM),
    ]);

    let bytes = written(&section);

    assert_eq!(payload(&bytes, TAG_READ_ONLY_VAR).unwrap().len(), 2 + 3 * 4);
}

/// REQ-VA-container-012: an entry starts with the variable's index, a u16.
#[spec_test(REQ_VA_container_012)]
fn container_spec_req_va_012_entry_starts_with_var_index() {
    let section = section_with(vec![entry(0x0102, read_only_reason::CONSTANT)]);

    let bytes = written(&section);

    let payload = payload(&bytes, TAG_READ_ONLY_VAR).unwrap();
    assert_eq!(&payload[2..4], &0x0102u16.to_le_bytes());
    let decoded = DebugSection::read_from(&mut Cursor::new(&bytes)).unwrap();
    assert_eq!(
        decoded.read_only_vars,
        Some(section.read_only_vars.unwrap())
    );
}

/// REQ-VA-container-013: the variable's index is followed by the reason, a
/// u8 (0 for `CONSTANT`, 1 for a variable the VM maintains), and a reserved
/// zero byte.
#[spec_test(REQ_VA_container_013)]
fn container_spec_req_va_013_entry_holds_reason_then_reserved_zero() {
    let section = section_with(vec![
        entry(5, read_only_reason::CONSTANT),
        entry(6, read_only_reason::MAINTAINED_BY_VM),
    ]);

    let bytes = written(&section);

    let payload = payload(&bytes, TAG_READ_ONLY_VAR).unwrap();
    assert_eq!(read_only_reason::CONSTANT, 0);
    assert_eq!(read_only_reason::MAINTAINED_BY_VM, 1);
    assert_eq!(&payload[4..6], &[0, 0]);
    assert_eq!(&payload[8..10], &[1, 0]);
    let decoded = DebugSection::read_from(&mut Cursor::new(&bytes)).unwrap();
    assert_eq!(decoded.read_only_vars, section.read_only_vars);
}

/// REQ-VA-container-014: a section with no Tag 11 payload reads as not
/// knowing the read-only variables, which is not the same as an empty table;
/// an empty table is written and read back as one.
#[spec_test(REQ_VA_container_014)]
fn container_spec_req_va_014_missing_table_is_unknown_not_empty() {
    let without = DebugSection {
        var_names: vec![VarNameEntry {
            var_index: VarIndex::new(0),
            function_id: FunctionId::GLOBAL_SCOPE,
            var_section: 0,
            iec_type_tag: 0,
            name: "x".into(),
            type_name: "BOOL".into(),
        }],
        ..DebugSection::default()
    };
    let empty = section_with(vec![]);

    let without_bytes = written(&without);
    let empty_bytes = written(&empty);

    assert_eq!(payload(&without_bytes, TAG_READ_ONLY_VAR), None);
    assert_eq!(
        payload(&empty_bytes, TAG_READ_ONLY_VAR),
        Some(&[0u8, 0][..])
    );
    let read = |bytes: &[u8]| DebugSection::read_from(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(read(&without_bytes).read_only_vars, None);
    assert_eq!(read(&empty_bytes).read_only_vars, Some(vec![]));
    let built = ContainerBuilder::new().read_only_vars(vec![]).build();
    assert_eq!(built.debug_section.unwrap().read_only_vars, Some(vec![]));
}

/// REQ-VA-container-015: an entry with a reason the reader does not know
/// still reads, so the variable is still read-only.
#[spec_test(REQ_VA_container_015)]
fn container_spec_req_va_015_unknown_reason_still_reads_as_read_only() {
    let section = section_with(vec![entry(7, 0x7F)]);

    let bytes = written(&section);

    let decoded = DebugSection::read_from(&mut Cursor::new(&bytes)).unwrap();
    assert_eq!(decoded.read_only_vars, Some(vec![entry(7, 0x7F)]));
}
