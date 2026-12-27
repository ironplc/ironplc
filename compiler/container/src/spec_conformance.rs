//! Spec conformance tests for the bytecode container format and instruction set.
//!
//! Each test is annotated with `#[spec_test(REQ_XX_NNN)]` which:
//! 1. Adds `#[test]`
//! 2. References a build-script-generated constant — compilation fails if the
//!    requirement was removed from the spec markdown.
//!
//! The `all_spec_requirements_have_tests` meta-test ensures every requirement
//! in the spec has at least one test here.
//!
//! See `specs/design/spec-conformance-testing.md` for full design.

use std::io::Cursor;
use std::vec;
use std::vec::Vec;

use spec_test_macro::spec_test;

use crate::builder::ContainerBuilder;
use crate::code_section::{CodeSection, FuncEntry};
use crate::constant_pool::{ConstEntry, ConstantPool};
use crate::debug_section::FuncNameEntry;
use crate::header::{
    FileHeader, FLAG_HAS_DEBUG_SECTION, FLAG_HAS_SYSTEM_TIME_OF_DAY, FLAG_HAS_SYSTEM_UPTIME,
    FLAG_HAS_TYPE_SECTION, FORMAT_VERSION, HEADER_SIZE, MAGIC,
};
use crate::id_types::{FbTypeId, FunctionId};
use crate::object_table::ObjectTable;
use crate::test_support::with_tampered_header;
use crate::type_section::{
    ArrayDescriptor, FbTypeDescriptor, FieldEntry, FieldType, TypeSection, UserFbDescriptor,
};
use crate::{integrity, opcode, ConstType, Container, ContainerError, ContainerRef};

// ---------------------------------------------------------------------------
// Meta-test: completeness check
// ---------------------------------------------------------------------------

#[test]
fn all_spec_requirements_have_tests() {
    // UNTESTED is computed by build.rs by scanning all .rs files under src/
    // for #[spec_test(REQ_...)] attributes.
    assert!(
        crate::spec_requirements::UNTESTED.is_empty(),
        "Requirements in spec with no conformance test: {:?}",
        crate::spec_requirements::UNTESTED
    );
}

// ---------------------------------------------------------------------------
// Container Format — File Header (REQ-CF-container-001 through REQ-CF-container-007)
// ---------------------------------------------------------------------------

/// REQ-CF-container-001: The file header is exactly 256 bytes.
#[spec_test(REQ_CF_container_001)]
fn container_spec_req_cf_001_header_size_is_256_bytes() {
    assert_eq!(core::mem::size_of::<FileHeader>(), HEADER_SIZE);
    assert_eq!(HEADER_SIZE, 256);
}

/// REQ-CF-container-002: Magic number is 0x49504C43 ("IPLC" in ASCII).
#[spec_test(REQ_CF_container_002)]
fn container_spec_req_cf_002_magic_is_iplc() {
    assert_eq!(MAGIC, 0x49504C43);
    // On disk (little-endian): bytes are [0x43, 0x4C, 0x50, 0x49].
    // The u32 value 0x49504C43 encodes "IPLC" MSB-first.
    let bytes = MAGIC.to_le_bytes();
    assert_eq!(bytes, [0x43, 0x4C, 0x50, 0x49]);
}

/// REQ-CF-container-003: Format version is 7.
#[spec_test(REQ_CF_container_003)]
fn container_spec_req_cf_003_format_version_is_7() {
    assert_eq!(FORMAT_VERSION, 7);
}

/// REQ-CF-container-004: All multi-byte values in the header are little-endian.
#[spec_test(REQ_CF_container_004)]
fn container_spec_req_cf_004_header_uses_little_endian() {
    let header = FileHeader::default();
    let mut buf = Vec::new();
    header.write_to(&mut buf).unwrap();

    // Magic at offset 0: 0x49504C43 in LE is [0x43, 0x4C, 0x50, 0x49]
    assert_eq!(&buf[0..4], &0x49504C43u32.to_le_bytes());

    // Format version at offset 4: 7u16 in LE is [0x07, 0x00]
    assert_eq!(&buf[4..6], &[0x07, 0x00]);
}

/// REQ-CF-container-005: Header field offsets match the spec table layout, totaling
/// 256 bytes with reserved at 218-255.
#[spec_test(REQ_CF_container_005)]
fn container_spec_req_cf_005_header_field_offsets() {
    // Write a header with distinctive values and verify byte offsets
    let header = FileHeader {
        num_variables: 0x1234,
        code_section_offset: 0xAABBCCDD,
        ..Default::default()
    };

    let mut buf = Vec::new();
    header.write_to(&mut buf).unwrap();
    assert_eq!(buf.len(), 256);

    // num_variables at offset 196 (u16 LE)
    assert_eq!(u16::from_le_bytes([buf[196], buf[197]]), 0x1234);

    // code_section_offset at offset 176 (u32 LE)
    assert_eq!(
        u32::from_le_bytes([buf[176], buf[177], buf[178], buf[179]]),
        0xAABBCCDD
    );

    // Bytes 40..72 are the reserved hash slot (formerly source_hash);
    // a default header must zero them.
    assert_eq!(&buf[40..72], &[0u8; 32]);
}

/// REQ-CF-container-006: Reserved bytes are 38 bytes at offsets 218-255.
#[spec_test(REQ_CF_container_006)]
fn container_spec_req_cf_006_reserved_is_38_bytes_at_offset_218() {
    let header = FileHeader::default();
    assert_eq!(header.reserved.len(), 38);

    let mut buf = Vec::new();
    header.write_to(&mut buf).unwrap();

    // Bytes 218..256 should all be zero (reserved)
    assert_eq!(&buf[218..256], &[0u8; 38]);
    // And that's exactly the end of the header
    assert_eq!(buf.len(), 256);
}

/// REQ-CF-container-007: Flags bit 0 is FLAG_HAS_SYSTEM_UPTIME (0x01), and
/// bit 3 is FLAG_HAS_SYSTEM_TIME_OF_DAY (0x08).
#[spec_test(REQ_CF_container_007)]
fn container_spec_req_cf_007_flags_bit0_is_system_uptime() {
    assert_eq!(FLAG_HAS_SYSTEM_UPTIME, 0x01);
    assert_eq!(FLAG_HAS_SYSTEM_TIME_OF_DAY, 0x08);

    // Verify the flag is at byte offset 7
    let header = FileHeader {
        flags: FLAG_HAS_SYSTEM_UPTIME,
        ..Default::default()
    };
    let mut buf = Vec::new();
    header.write_to(&mut buf).unwrap();
    assert_eq!(buf[7], 0x01);
}

// ---------------------------------------------------------------------------
// Container Format — File Layout (REQ-CF-container-010 through REQ-CF-container-016)
// ---------------------------------------------------------------------------

/// Serializes `container` and parses the header back out of the bytes, so
/// every assertion below is about what is on disk, not what the builder
/// held in memory.
fn write_and_read_header(container: &crate::Container) -> (Vec<u8>, FileHeader) {
    let mut buf = Vec::new();
    container.write_to(&mut buf).unwrap();
    let header = FileHeader::read_from(&mut Cursor::new(&buf[..HEADER_SIZE])).unwrap();
    (buf, header)
}

/// A container carrying every section, both optional ones included.
fn full_container_bytes() -> (Vec<u8>, FileHeader) {
    let mut builder = ContainerBuilder::new();
    builder.add_array_descriptor(0, 4, 0);
    let container = builder
        .num_variables(1)
        .add_i32_constant(1)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 1, 1, 0)
        .add_func_name(FuncNameEntry {
            function_id: FunctionId::INIT,
            name: "MAIN".into(),
        })
        .build();
    write_and_read_header(&container)
}

/// A container carrying only the mandatory sections.
fn minimal_container_bytes() -> (Vec<u8>, FileHeader) {
    let container = ContainerBuilder::new()
        .num_variables(1)
        .add_i32_constant(1)
        .add_function(FunctionId::INIT, &[opcode::RET_VOID], 1, 1, 0)
        .build();
    write_and_read_header(&container)
}

/// REQ-CF-container-010: Sections appear in the order header, task table,
/// type section, constant pool, code section, debug section. The signature
/// sections that precede the task table are planned and not yet emitted.
#[spec_test(REQ_CF_container_010)]
fn container_spec_req_cf_010_sections_appear_in_fixed_order() {
    let (_, h) = full_container_bytes();
    assert_eq!(h.task_section_offset, HEADER_SIZE as u32);
    assert!(h.task_section_offset < h.type_section_offset);
    assert!(h.type_section_offset < h.const_section_offset);
    assert!(h.const_section_offset < h.code_section_offset);
    assert!(h.code_section_offset < h.debug_section_offset);
}

/// REQ-CF-container-011: Every section starts where the previous present one
/// ends, with no padding; with no signature sections emitted the task table
/// therefore starts at 256.
#[spec_test(REQ_CF_container_011)]
fn container_spec_req_cf_011_sections_are_contiguous() {
    let (buf, h) = full_container_bytes();
    assert_eq!(h.task_section_offset, 256);
    assert_eq!(
        h.type_section_offset,
        h.task_section_offset + h.task_section_size
    );
    assert_eq!(
        h.const_section_offset,
        h.type_section_offset + h.type_section_size
    );
    assert_eq!(
        h.code_section_offset,
        h.const_section_offset + h.const_section_size
    );
    assert_eq!(
        h.debug_section_offset,
        h.code_section_offset + h.code_section_size
    );
    assert_eq!(
        buf.len() as u32,
        h.debug_section_offset + h.debug_section_size
    );

    // With the optional sections absent the constant pool follows the task
    // table directly and the file ends with the code section.
    let (buf, h) = minimal_container_bytes();
    assert_eq!(
        h.const_section_offset,
        h.task_section_offset + h.task_section_size
    );
    assert_eq!(
        buf.len() as u32,
        h.code_section_offset + h.code_section_size
    );
}

/// REQ-CF-container-012: An absent optional section has offset 0 and size 0.
#[spec_test(REQ_CF_container_012)]
fn container_spec_req_cf_012_absent_sections_have_zero_offset_and_size() {
    let (_, h) = minimal_container_bytes();
    assert_eq!(h.type_section_offset, 0);
    assert_eq!(h.type_section_size, 0);
    assert_eq!(h.debug_section_offset, 0);
    assert_eq!(h.debug_section_size, 0);
}

/// REQ-CF-container-013: Flag bit 1 (0x02) is set iff a debug section is present.
#[spec_test(REQ_CF_container_013)]
fn container_spec_req_cf_013_flag_bit1_iff_debug_section() {
    assert_eq!(FLAG_HAS_DEBUG_SECTION, 0x02);
    let (buf, h) = full_container_bytes();
    assert_ne!(h.flags & FLAG_HAS_DEBUG_SECTION, 0);
    assert_ne!(buf[7] & 0x02, 0);
    let (_, h) = minimal_container_bytes();
    assert_eq!(h.flags & FLAG_HAS_DEBUG_SECTION, 0);
}

/// REQ-CF-container-014: Flag bit 2 (0x04) is set iff a type section is present.
#[spec_test(REQ_CF_container_014)]
fn container_spec_req_cf_014_flag_bit2_iff_type_section() {
    assert_eq!(FLAG_HAS_TYPE_SECTION, 0x04);
    let (buf, h) = full_container_bytes();
    assert_ne!(h.flags & FLAG_HAS_TYPE_SECTION, 0);
    assert_ne!(buf[7] & 0x04, 0);
    let (_, h) = minimal_container_bytes();
    assert_eq!(h.flags & FLAG_HAS_TYPE_SECTION, 0);
}

/// REQ-CF-container-015: Bits 3–7 are written as zero and no bit marks a
/// signature section: a container with every section sets exactly the debug
/// and type bits.
#[spec_test(REQ_CF_container_015)]
fn container_spec_req_cf_015_no_other_flag_bits_are_written() {
    let (_, h) = full_container_bytes();
    assert_eq!(h.flags, FLAG_HAS_DEBUG_SECTION | FLAG_HAS_TYPE_SECTION);
    assert_eq!(h.flags & 0xF8, 0);
    let (_, h) = minimal_container_bytes();
    assert_eq!(h.flags, 0);
}

/// REQ-CF-container-016: Without signature sections all four signature
/// directory entries are zero.
#[spec_test(REQ_CF_container_016)]
fn container_spec_req_cf_016_signature_directory_entries_are_zero() {
    let (_, h) = full_container_bytes();
    assert_eq!(h.sig_section_offset, 0);
    assert_eq!(h.sig_section_size, 0);
    assert_eq!(h.debug_sig_offset, 0);
    assert_eq!(h.debug_sig_size, 0);
}

// ---------------------------------------------------------------------------
// Container Format — Content and Debug Hashes (REQ-CF-container-028 through
// REQ-CF-container-034)
// ---------------------------------------------------------------------------

/// The bytes of one section, as the header's directory locates it.
fn section(buf: &[u8], offset: u32, size: u32) -> &[u8] {
    &buf[offset as usize..(offset + size) as usize]
}

/// The file index of the last byte of a section.
fn last_byte_of(offset: u32, size: u32) -> usize {
    (offset + size - 1) as usize
}

/// Asserts that both readers reject `buf` with `ContentHashMismatch` once
/// the byte at `index` is flipped.
fn assert_flipped_byte_is_rejected(buf: &[u8], index: usize) {
    let mut tampered = buf.to_vec();
    tampered[index] ^= 0xFF;
    assert!(matches!(
        Container::read_from(&mut Cursor::new(&tampered)),
        Err(ContainerError::ContentHashMismatch)
    ));
    let mut offsets = vec![0u32; 4];
    assert!(matches!(
        ContainerRef::from_slice(&tampered, &mut offsets),
        Err(ContainerError::ContentHashMismatch)
    ));
}

/// The header image the content hash covers, recomputed from the spec's
/// description rather than from `integrity::masked_header`.
fn spec_masked_header(buf: &[u8]) -> Vec<u8> {
    let mut image = buf[..HEADER_SIZE].to_vec();
    image[7] &= !FLAG_HAS_DEBUG_SECTION;
    image[8..40].fill(0);
    image[72..104].fill(0);
    image[136..192].fill(0);
    image
}

/// BLAKE3 over the masked header followed by each section in file order,
/// each located by the header's directory.
fn spec_content_hash(buf: &[u8], h: &FileHeader) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&spec_masked_header(buf));
    hasher.update(section(buf, h.task_section_offset, h.task_section_size));
    hasher.update(section(buf, h.type_section_offset, h.type_section_size));
    hasher.update(section(buf, h.const_section_offset, h.const_section_size));
    hasher.update(section(buf, h.code_section_offset, h.code_section_size));
    *hasher.finalize().as_bytes()
}

/// REQ-CF-container-028: content_hash is BLAKE3 over the masked header, task
/// table, type section, constant pool and code section in file order; an
/// absent type section contributes nothing.
#[spec_test(REQ_CF_container_028)]
fn container_spec_req_cf_028_content_hash_covers_header_task_type_const_and_code() {
    let (buf, h) = full_container_bytes();
    assert_eq!(h.content_hash, spec_content_hash(&buf, &h));
    assert_ne!(h.content_hash, integrity::NO_HASH);

    let (buf, h) = minimal_container_bytes();
    assert_eq!(h.type_section_size, 0);
    assert_eq!(h.content_hash, spec_content_hash(&buf, &h));
}

/// REQ-CF-container-034: the hashed header image zeroes exactly
/// content_hash, debug_hash and the section directory, and clears the debug
/// flag bit; every other header byte is covered.
#[spec_test(REQ_CF_container_034)]
fn container_spec_req_cf_034_header_image_masks_hashes_directory_and_debug_flag() {
    let (buf, _) = full_container_bytes();
    let header: [u8; HEADER_SIZE] = buf[..HEADER_SIZE].try_into().unwrap();
    let image = integrity::masked_header(&header);
    assert_eq!(image.to_vec(), spec_masked_header(&buf));

    // The masked bytes carry nothing; the rest carries the header verbatim.
    assert_eq!(image[7] & FLAG_HAS_DEBUG_SECTION, 0);
    assert_eq!(&image[8..40], &[0u8; 32]);
    assert_eq!(&image[72..104], &[0u8; 32]);
    assert_eq!(&image[136..192], &[0u8; 56]);
    assert_eq!(&image[0..7], &header[0..7]);
    assert_eq!(&image[40..72], &header[40..72]);
    assert_eq!(&image[104..136], &header[104..136]);
    assert_eq!(&image[192..256], &header[192..256]);
}

/// REQ-CF-container-029: debug_hash is BLAKE3 over the debug section bytes,
/// and all zeros when there is no debug section.
#[spec_test(REQ_CF_container_029)]
fn container_spec_req_cf_029_debug_hash_covers_debug_section() {
    let (buf, h) = full_container_bytes();
    let debug = section(&buf, h.debug_section_offset, h.debug_section_size);
    assert_eq!(h.debug_hash, *blake3::hash(debug).as_bytes());

    let (_, h) = minimal_container_bytes();
    assert_eq!(h.debug_hash, integrity::NO_HASH);
}

/// REQ-CF-container-030: a byte changed in the covered header bytes or in
/// any hashed section is rejected with ContentHashMismatch by both readers.
#[spec_test(REQ_CF_container_030)]
fn container_spec_req_cf_030_modified_hashed_content_is_rejected() {
    let (buf, h) = full_container_bytes();
    // Header: `profile` (byte 6) and `data_region_bytes` (bytes 198–201)
    // are covered and not otherwise validated by the reader.
    assert_flipped_byte_is_rejected(&buf, 6);
    assert_flipped_byte_is_rejected(&buf, 198);
    assert_flipped_byte_is_rejected(
        &buf,
        last_byte_of(h.task_section_offset, h.task_section_size),
    );
    assert_flipped_byte_is_rejected(
        &buf,
        last_byte_of(h.type_section_offset, h.type_section_size),
    );
    assert_flipped_byte_is_rejected(
        &buf,
        last_byte_of(h.const_section_offset, h.const_section_size),
    );
    assert_flipped_byte_is_rejected(
        &buf,
        last_byte_of(h.code_section_offset, h.code_section_size),
    );
}

/// REQ-CF-container-031: an all-zero content_hash is not checked, so a
/// container that would otherwise be rejected loads.
#[spec_test(REQ_CF_container_031)]
fn container_spec_req_cf_031_zero_content_hash_is_not_checked() {
    let (buf, h) = full_container_bytes();
    let mut unhashed = with_tampered_header(&buf, |h| h.content_hash = integrity::NO_HASH);
    unhashed[last_byte_of(h.code_section_offset, h.code_section_size)] ^= 0xFF;

    assert!(Container::read_from(&mut Cursor::new(&unhashed)).is_ok());
    let mut offsets = vec![0u32; 4];
    assert!(ContainerRef::from_slice(&unhashed, &mut offsets).is_ok());
}

/// REQ-CF-container-032: a debug section that does not reproduce a nonzero
/// debug_hash is discarded; the container still loads.
#[spec_test(REQ_CF_container_032)]
fn container_spec_req_cf_032_debug_hash_mismatch_discards_debug_section() {
    let (mut buf, h) = full_container_bytes();
    // Change a byte the parser accepts either way: the function name.
    let debug = section(&buf, h.debug_section_offset, h.debug_section_size);
    let name_at = debug.windows(4).position(|w| w == b"MAIN").unwrap();
    buf[h.debug_section_offset as usize + name_at] = b'X';

    let container = Container::read_from(&mut Cursor::new(&buf)).unwrap();
    assert!(container.debug_section.is_none());
    assert_eq!(container.code.functions.len(), 1);

    // The same bytes parse once the hash says nothing about them, so it was
    // the hash check that discarded the section, not the parser.
    let unhashed = with_tampered_header(&buf, |h| h.debug_hash = integrity::NO_HASH);
    let container = Container::read_from(&mut Cursor::new(&unhashed)).unwrap();
    assert!(container.debug_section.is_some());
}

/// REQ-CF-container-033: stripping the debug section leaves content_hash
/// valid, so the stripped container loads unchanged.
#[spec_test(REQ_CF_container_033)]
fn container_spec_req_cf_033_stripped_debug_section_keeps_content_hash_valid() {
    let (buf, h) = full_container_bytes();
    let stripped = with_tampered_header(&buf[..h.debug_section_offset as usize], |h| {
        h.debug_section_offset = 0;
        h.debug_section_size = 0;
        h.debug_hash = integrity::NO_HASH;
        h.flags &= !FLAG_HAS_DEBUG_SECTION;
    });

    let container = Container::read_from(&mut Cursor::new(&stripped)).unwrap();
    assert_eq!(container.header.content_hash, h.content_hash);
    assert!(container.debug_section.is_none());
    assert_eq!(container.code.functions.len(), 1);
}

// ---------------------------------------------------------------------------
// Container Format — Type Section (REQ-CF-container-008 through REQ-CF-container-009,
// REQ-CF-container-018 through REQ-CF-container-021)
// ---------------------------------------------------------------------------

fn write_type_section(section: &TypeSection) -> Vec<u8> {
    let mut buf = Vec::new();
    section.write_to(&mut buf).unwrap();
    buf
}

/// REQ-CF-container-018: The type section is FB type descriptors, then array
/// descriptors, then user FB descriptors, each behind a u16 count.
#[spec_test(REQ_CF_container_018)]
fn container_spec_req_cf_018_type_section_sub_table_order() {
    let section = TypeSection {
        fb_types: vec![FbTypeDescriptor {
            type_id: FbTypeId::new(0x0A),
            fields: vec![FieldEntry {
                field_type: FieldType::I32,
                field_extra: 0,
            }],
        }],
        array_descriptors: vec![ArrayDescriptor::new(FieldType::F64 as u8, 3, 0)],
        user_fb_types: vec![UserFbDescriptor {
            type_id: FbTypeId::new(0x0B),
            function_id: FunctionId::new(2),
            var_offset: 5,
            num_fields: 1,
        }],
        object_table: ObjectTable::default(),
    };
    let buf = write_type_section(&section);
    // fb count(2) + fb header(4) + one field(4) = 10, then array count(2) +
    // descriptor(12) = 24, then user count(2) + descriptor(8) = 34, then the
    // object table's three counts(8) = 42.
    assert_eq!(buf.len(), 42);
    assert_eq!(&buf[0..2], &1u16.to_le_bytes());
    assert_eq!(&buf[2..4], &0x0Au16.to_le_bytes());
    assert_eq!(&buf[10..12], &1u16.to_le_bytes());
    assert_eq!(buf[12], FieldType::F64 as u8);
    assert_eq!(&buf[24..26], &1u16.to_le_bytes());
    assert_eq!(&buf[26..28], &0x0Bu16.to_le_bytes());
}

/// REQ-CF-container-019: An ArrayDescriptor is element_type u8, reserved u8,
/// total_elements u32, element_extra u16, element_stride u32 — 12 bytes.
#[spec_test(REQ_CF_container_019)]
fn container_spec_req_cf_019_array_descriptor_is_12_bytes() {
    let section = TypeSection {
        array_descriptors: vec![ArrayDescriptor {
            element_type: FieldType::String as u8,
            total_elements: 0x0102_0304,
            element_extra: 0x0506,
            element_stride: 0x0708_090A,
        }],
        ..Default::default()
    };
    let buf = write_type_section(&section);
    // fb count(2) + array count(2) + descriptor(12) + user count(2) +
    // object table counts(8)
    assert_eq!(buf.len(), 26);
    assert_eq!(
        &buf[4..16],
        &[
            FieldType::String as u8,
            0,
            0x04,
            0x03,
            0x02,
            0x01,
            0x06,
            0x05,
            0x0A,
            0x09,
            0x08,
            0x07
        ]
    );
}

/// REQ-CF-container-020: A UserFbDescriptor is type_id u16, function_id u16,
/// var_offset u16, num_fields u8, reserved u8 — 8 bytes.
#[spec_test(REQ_CF_container_020)]
fn container_spec_req_cf_020_user_fb_descriptor_is_8_bytes() {
    let section = TypeSection {
        user_fb_types: vec![UserFbDescriptor {
            type_id: FbTypeId::new(0x0102),
            function_id: FunctionId::new(0x0304),
            var_offset: 0x0506,
            num_fields: 7,
        }],
        ..Default::default()
    };
    let buf = write_type_section(&section);
    // fb count(2) + array count(2) + user count(2) + descriptor(8) +
    // object table counts(8)
    assert_eq!(buf.len(), 22);
    assert_eq!(&buf[6..14], &[0x02, 0x01, 0x04, 0x03, 0x06, 0x05, 7, 0]);
}

/// REQ-CF-container-021: An FB type descriptor is a 4-byte header (type_id
/// u16, num_fields u8, reserved u8) followed by its FieldEntry records.
#[spec_test(REQ_CF_container_021)]
fn container_spec_req_cf_021_fb_type_descriptor_header_is_4_bytes() {
    let section = TypeSection {
        fb_types: vec![FbTypeDescriptor {
            type_id: FbTypeId::new(0x0102),
            fields: vec![
                FieldEntry {
                    field_type: FieldType::I32,
                    field_extra: 0,
                },
                FieldEntry {
                    field_type: FieldType::String,
                    field_extra: 0x0708,
                },
            ],
        }],
        ..Default::default()
    };
    let buf = write_type_section(&section);
    // fb count(2) + header(4) + 2 fields(8) + array count(2) + user count(2)
    // + object table counts(8)
    assert_eq!(buf.len(), 26);
    assert_eq!(&buf[2..6], &[0x02, 0x01, 2, 0]);
    assert_eq!(&buf[6..10], &[FieldType::I32 as u8, 0, 0, 0]);
    assert_eq!(&buf[10..14], &[FieldType::String as u8, 0, 0x08, 0x07]);
}

// ---------------------------------------------------------------------------
// Container Format — Constant Pool and Code Section (REQ-CF-container-022
// through REQ-CF-container-024)
// ---------------------------------------------------------------------------

fn write_code_section(section: &CodeSection) -> Vec<u8> {
    let mut buf = Vec::new();
    section.write_to(&mut buf).unwrap();
    buf
}

/// REQ-CF-container-022: A FuncEntry is 16 bytes with num_params at offset 14.
#[spec_test(REQ_CF_container_022)]
fn container_spec_req_cf_022_func_entry_is_16_bytes() {
    let section = CodeSection {
        functions: vec![FuncEntry {
            function_id: FunctionId::new(0x0102),
            code_offset: 0x0304_0506,
            code_length: 1,
            max_stack_depth: 0x0708,
            num_locals: 0x090A,
            num_params: 0x0B0C,
        }],
        bytecode: vec![opcode::RET_VOID],
    };
    assert_eq!(section.section_size(), 17);
    let buf = write_code_section(&section);
    assert_eq!(buf.len(), 17);
    assert_eq!(&buf[0..2], &[0x02, 0x01]);
    assert_eq!(&buf[2..6], &[0x06, 0x05, 0x04, 0x03]);
    assert_eq!(&buf[6..10], &[1, 0, 0, 0]);
    assert_eq!(&buf[10..12], &[0x08, 0x07]);
    assert_eq!(&buf[12..14], &[0x0A, 0x09]);
    assert_eq!(&buf[14..16], &[0x0C, 0x0B]);
}

/// REQ-CF-container-023: Bodies follow the directory immediately; a body is
/// at 16 × num_functions + code_offset within the section.
#[spec_test(REQ_CF_container_023)]
fn container_spec_req_cf_023_bodies_follow_directory() {
    let section = CodeSection {
        functions: vec![
            FuncEntry {
                function_id: FunctionId::new(0),
                code_offset: 0,
                code_length: 1,
                max_stack_depth: 0,
                num_locals: 0,
                num_params: 0,
            },
            FuncEntry {
                function_id: FunctionId::new(1),
                code_offset: 1,
                code_length: 2,
                max_stack_depth: 0,
                num_locals: 0,
                num_params: 0,
            },
        ],
        bytecode: vec![0xAA, 0xBB, 0xCC],
    };
    let buf = write_code_section(&section);
    assert_eq!(buf.len(), 2 * 16 + 3);
    assert_eq!(&buf[32..35], &[0xAA, 0xBB, 0xCC]);
    assert_eq!(&buf[32 + 1..32 + 3], &[0xBB, 0xCC]);
}

/// REQ-CF-container-024: A ConstEntry is const_type u8, char_width u8,
/// size u16, then exactly `size` value bytes; strings carry no length prefix.
#[spec_test(REQ_CF_container_024)]
fn container_spec_req_cf_024_const_entry_header_and_value() {
    let mut pool = ConstantPool::default();
    pool.push(ConstEntry::i32(0x0102_0304));
    pool.push(ConstEntry::string(b"hi".to_vec()));
    let mut buf = Vec::new();
    pool.write_to(&mut buf).unwrap();
    assert_eq!(
        buf,
        vec![
            2,
            0, // count
            ConstType::I32 as u8,
            0,
            4,
            0,
            0x04,
            0x03,
            0x02,
            0x01, // i32
            ConstType::Str as u8,
            1,
            2,
            0,
            b'h',
            b'i', // STRING "hi"
        ]
    );
}

// ---------------------------------------------------------------------------
// Container Format — Loading Sequence (REQ-CF-container-026 through
// REQ-CF-container-027)
// ---------------------------------------------------------------------------

/// REQ-CF-container-026: A wrong magic is rejected with InvalidMagic.
#[spec_test(REQ_CF_container_026)]
fn container_spec_req_cf_026_wrong_magic_is_rejected() {
    let mut bytes = [0u8; HEADER_SIZE];
    bytes[0..4].copy_from_slice(&(MAGIC + 1).to_le_bytes());
    bytes[4..6].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    assert!(matches!(
        FileHeader::from_bytes(&bytes),
        Err(ContainerError::InvalidMagic)
    ));
}

/// REQ-CF-container-027: A format_version other than FORMAT_VERSION is
/// rejected with UnsupportedVersion.
#[spec_test(REQ_CF_container_027)]
fn container_spec_req_cf_027_unsupported_version_is_rejected() {
    let mut bytes = [0u8; HEADER_SIZE];
    bytes[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    bytes[4..6].copy_from_slice(&(FORMAT_VERSION + 1).to_le_bytes());
    assert!(matches!(
        FileHeader::from_bytes(&bytes),
        Err(ContainerError::UnsupportedVersion)
    ));
}

// ---------------------------------------------------------------------------
// Container Format — Type Section (REQ-CF-container-008 through REQ-CF-container-009)
// ---------------------------------------------------------------------------

/// REQ-CF-container-008: Each FieldEntry is 4 bytes.
#[spec_test(REQ_CF_container_008)]
fn container_spec_req_cf_008_field_entry_is_4_bytes() {
    let section = TypeSection {
        fb_types: vec![FbTypeDescriptor {
            type_id: FbTypeId::new(0),
            fields: vec![FieldEntry {
                field_type: FieldType::I32,
                field_extra: 0,
            }],
        }],
        ..Default::default()
    };
    let mut buf = Vec::new();
    section.write_to(&mut buf).unwrap();
    // fb_count(2) + type_id(2) + num_fields(1) + reserved(1) + field(4)
    //   + array_count(2) + user_fb_count(2) + object table counts(8) = 22
    // The single field entry occupies exactly 4 bytes (bytes 6..10).
    assert_eq!(buf.len(), 22);
}

/// REQ-CF-container-009: FieldType/var_type encoding values 0 through 10.
#[spec_test(REQ_CF_container_009)]
fn container_spec_req_cf_009_field_type_encoding_values() {
    assert_eq!(FieldType::I32 as u8, 0);
    assert_eq!(FieldType::U32 as u8, 1);
    assert_eq!(FieldType::I64 as u8, 2);
    assert_eq!(FieldType::U64 as u8, 3);
    assert_eq!(FieldType::F32 as u8, 4);
    assert_eq!(FieldType::F64 as u8, 5);
    assert_eq!(FieldType::String as u8, 6);
    assert_eq!(FieldType::WString as u8, 7);
    assert_eq!(FieldType::FbInstance as u8, 8);
    assert_eq!(FieldType::Time as u8, 9);
    assert_eq!(FieldType::Slot as u8, 10);
    // Values 0-10 are valid; 11 is invalid
    for tag in 0..=10u8 {
        assert!(FieldType::from_u8(tag).is_ok());
    }
    assert!(FieldType::from_u8(11).is_err());
}

// ---------------------------------------------------------------------------
// Enumeration debug section — ENUM_DEF payload (cross-crate: this requirement
// is defined in enumeration-codegen.md but owned here because the on-disk
// ENUM_DEF format is a container concern. codegen owns the rest of that doc.)
// ---------------------------------------------------------------------------

/// REQ-EN-container-061: ENUM_DEF sub-table roundtrips through write/read.
#[spec_test(REQ_EN_container_061)]
fn container_spec_req_en_061_enum_def_payload_roundtrips() {
    use crate::debug_section::{DebugSection, EnumDefEntry};
    use std::io::Cursor;

    let section = DebugSection {
        var_names: vec![],
        func_names: vec![],
        line_map: vec![],
        string_layouts: vec![],
        source_files: vec![],
        enum_defs: vec![EnumDefEntry::positional(
            "COLOR",
            vec!["RED".into(), "GREEN".into(), "BLUE".into()],
        )],
        read_only_vars: None,
        task_names: vec![],
    };
    let mut buf = Vec::new();
    section.write_to(&mut buf).unwrap();

    let decoded = DebugSection::read_from(&mut Cursor::new(&buf)).unwrap();
    assert_eq!(decoded.enum_defs.len(), 1);
    assert_eq!(decoded.enum_defs[0].type_name, "COLOR");
    assert_eq!(decoded.enum_defs[0].values, vec!["RED", "GREEN", "BLUE"]);
    assert_eq!(decoded.enum_defs[0].ordinals, vec![0, 1, 2]);
}
