//! Tests for the values of enumeration members: debug section Tag 12,
//! `ENUM_VALUE`, beside the names of Tag 9, `ENUM_DEF`.
//!
//! Each test is the conformance test of a container-owned requirement of
//! enumeration code generation (`REQ-EN-container-*`). See
//! `specs/design/enumeration-codegen.md` §7.

use std::io::Cursor;
use std::string::String;
use std::vec;
use std::vec::Vec;

use spec_test_macro::spec_test;

use crate::debug_section::{DebugSection, EnumDefEntry};
use crate::debug_section_bytes::{payload, section_bytes, written};
use crate::ContainerError;

/// Tag 9, `ENUM_DEF`.
const TAG_ENUM_DEF: u16 = 9;

/// Tag 12, `ENUM_VALUE`.
const TAG_ENUM_VALUE: u16 = 12;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).into()).collect()
}

/// `TYPE E : (A := 1, B := 5, C); END_TYPE`.
fn explicit() -> EnumDefEntry {
    EnumDefEntry {
        type_name: "E".into(),
        values: names(&["A", "B", "C"]),
        ordinals: vec![1, 5, 6],
    }
}

/// `TYPE COLOR : (RED, GREEN, BLUE); END_TYPE`.
fn positional() -> EnumDefEntry {
    EnumDefEntry::positional("COLOR", names(&["RED", "GREEN", "BLUE"]))
}

fn section_with(enum_defs: Vec<EnumDefEntry>) -> DebugSection {
    DebugSection {
        enum_defs,
        ..DebugSection::default()
    }
}

fn read(bytes: &[u8]) -> Result<DebugSection, ContainerError> {
    DebugSection::read_from(&mut Cursor::new(bytes))
}

/// A Tag 9 payload of one type, `type_name`, whose members are `members`.
fn enum_def_payload(type_name: &str, members: &[&str]) -> Vec<u8> {
    let mut bytes = 1u16.to_le_bytes().to_vec();
    short_string(type_name, &mut bytes);
    bytes.extend_from_slice(&(members.len() as u16).to_le_bytes());
    for member in members {
        short_string(member, &mut bytes);
    }
    bytes
}

/// A Tag 12 payload of one type, `type_name`, whose members hold `values`.
fn enum_value_payload(type_name: &str, values: &[i32]) -> Vec<u8> {
    let mut bytes = 1u16.to_le_bytes().to_vec();
    short_string(type_name, &mut bytes);
    bytes.extend_from_slice(&(values.len() as u16).to_le_bytes());
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn short_string(text: &str, out: &mut Vec<u8>) {
    out.push(text.len() as u8);
    out.extend_from_slice(text.as_bytes());
}

/// REQ-EN-container-065: a Tag 12 entry is the type's name, then the number
/// of its members, then the value of each as a little-endian `i32`, in the
/// order Tag 9 names them.
#[spec_test(REQ_EN_container_065)]
fn write_to_when_member_values_explicit_then_tag_12_holds_values_in_member_order() {
    let bytes = written(&section_with(vec![explicit()]));

    assert_eq!(
        payload(&bytes, TAG_ENUM_VALUE).unwrap(),
        enum_value_payload("E", &[1, 5, 6]).as_slice()
    );
}

/// REQ-EN-container-065: the values read back as written.
#[spec_test(REQ_EN_container_065)]
fn read_from_when_tag_12_written_then_members_hold_recorded_values() {
    let section = read(&written(&section_with(vec![explicit(), positional()]))).unwrap();

    assert_eq!(section.enum_defs, vec![explicit(), positional()]);
}

/// REQ-EN-container-066: only a type whose members do not all hold their
/// positions has a Tag 12 entry.
#[spec_test(REQ_EN_container_066)]
fn write_to_when_one_type_positional_then_tag_12_records_only_other() {
    let bytes = written(&section_with(vec![explicit(), positional()]));

    assert_eq!(
        payload(&bytes, TAG_ENUM_VALUE).unwrap(),
        enum_value_payload("E", &[1, 5, 6]).as_slice()
    );
}

/// REQ-EN-container-066: with every type positional, the section has no
/// Tag 12, so its bytes are those an older compiler wrote.
#[spec_test(REQ_EN_container_066)]
fn write_to_when_every_type_positional_then_no_tag_12() {
    let bytes = written(&section_with(vec![positional()]));

    assert_eq!(payload(&bytes, TAG_ENUM_VALUE), None);
    assert_eq!(
        bytes,
        section_bytes(&[(
            TAG_ENUM_DEF,
            enum_def_payload("COLOR", &["RED", "GREEN", "BLUE"])
        )])
    );
}

/// REQ-EN-container-067: without Tag 12, as in a container from an older
/// compiler, each member holds its position.
#[spec_test(REQ_EN_container_067)]
fn read_from_when_no_tag_12_then_members_hold_positions() {
    let bytes = section_bytes(&[(TAG_ENUM_DEF, enum_def_payload("E", &["A", "B", "C"]))]);

    let section = read(&bytes).unwrap();

    assert_eq!(section.enum_defs[0].ordinals, vec![0, 1, 2]);
}

/// REQ-EN-container-067: Tags may come in either order.
#[spec_test(REQ_EN_container_067)]
fn read_from_when_tag_12_before_tag_9_then_members_hold_recorded_values() {
    let bytes = section_bytes(&[
        (TAG_ENUM_VALUE, enum_value_payload("E", &[1, 5, 6])),
        (TAG_ENUM_DEF, enum_def_payload("E", &["A", "B", "C"])),
    ]);

    let section = read(&bytes).unwrap();

    assert_eq!(section.enum_defs, vec![explicit()]);
}

/// REQ-EN-container-068: a Tag 12 entry for a type Tag 9 does not name makes
/// the section invalid.
#[spec_test(REQ_EN_container_068)]
fn read_from_when_tag_12_names_unknown_type_then_invalid() {
    let bytes = section_bytes(&[
        (TAG_ENUM_DEF, enum_def_payload("E", &["A", "B", "C"])),
        (TAG_ENUM_VALUE, enum_value_payload("F", &[1, 5, 6])),
    ]);

    assert!(matches!(
        read(&bytes),
        Err(ContainerError::InvalidDebugSection)
    ));
}

/// REQ-EN-container-068: a Tag 12 entry with a different number of members
/// than the type's Tag 9 entry makes the section invalid.
#[spec_test(REQ_EN_container_068)]
fn read_from_when_tag_12_member_count_differs_then_invalid() {
    let bytes = section_bytes(&[
        (TAG_ENUM_DEF, enum_def_payload("E", &["A", "B", "C"])),
        (TAG_ENUM_VALUE, enum_value_payload("E", &[1, 5])),
    ]);

    assert!(matches!(
        read(&bytes),
        Err(ContainerError::InvalidDebugSection)
    ));
}

#[test]
fn is_positional_when_values_are_positions_then_true() {
    assert!(positional().is_positional());
    assert!(!explicit().is_positional());
}
