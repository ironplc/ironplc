//! Test helpers that look at the bytes a debug section writes.

use std::vec::Vec;

use crate::debug_section::DebugSection;

/// The bytes `section` writes. Fails the test unless they are as many as
/// [`DebugSection::section_size`] says.
pub(crate) fn written(section: &DebugSection) -> Vec<u8> {
    let mut bytes = Vec::new();
    section.write_to(&mut bytes).unwrap();
    assert_eq!(section.section_size(), bytes.len() as u32);
    bytes
}

/// The payload of the sub-table `tag` in the debug section `bytes`, found
/// through the directory; `None` when the directory does not list it.
pub(crate) fn payload(bytes: &[u8], tag: u16) -> Option<&[u8]> {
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

/// A debug section of the sub-tables `tables`, each a tag and its payload,
/// in that order.
pub(crate) fn section_bytes(tables: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(tables.len() as u16).to_le_bytes());
    for (tag, payload) in tables {
        bytes.extend_from_slice(&tag.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    }
    for (_, payload) in tables {
        bytes.extend_from_slice(payload);
    }
    bytes
}
