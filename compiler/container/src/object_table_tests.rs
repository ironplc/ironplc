//! Tests of the object table: its bytes on disk, and the check that it
//! describes storage a container has
//! (`specs/design/bytecode-container-format.md`, "Object Table").

use std::io::Cursor;
use std::string::ToString;
use std::vec;
use std::vec::Vec;

use rstest::rstest;
use spec_test_macro::spec_test;

use crate::object_table::{
    HeldField, HeldType, ObjectTable, ObjectTableDefect, RunObject, ScalarForm, SlotObject,
};
use crate::type_section::TypeSection;
use crate::{CharWidth, ContainerBuilder, ContainerError, VarIndex};

const B32: HeldType = HeldType::Scalar(ScalarForm::B32);

/// The bytes `table` is written as.
fn written(table: &ObjectTable) -> Vec<u8> {
    let mut buf = Vec::new();
    table.write_to(&mut buf).unwrap();
    buf
}

/// The table `bytes` are read as.
fn read(bytes: &[u8]) -> Result<ObjectTable, ContainerError> {
    ObjectTable::read_from(&mut Cursor::new(bytes))
}

/// A table of `held_types` with a run object of the last of them at the
/// start of the data region.
fn one_run(held_types: Vec<HeldType>) -> ObjectTable {
    let held_type = (held_types.len() - 1) as u16;
    ObjectTable {
        held_types,
        slots: vec![],
        runs: vec![RunObject {
            data_offset: 0,
            held_type,
        }],
    }
}

/// A slot object of the held type 0 at the slot `var_index`.
fn slot(var_index: u16) -> SlotObject {
    SlotObject {
        var_index: VarIndex::new(var_index),
        held_type: 0,
    }
}

/// A table with one scalar held type and `slots`.
fn of_slots(slots: Vec<SlotObject>) -> ObjectTable {
    ObjectTable {
        held_types: vec![B32],
        slots,
        runs: vec![],
    }
}

/// A table with one 8-byte held type and a run object at each of `starts`.
fn of_runs(starts: &[u32]) -> ObjectTable {
    ObjectTable {
        held_types: vec![B32],
        slots: vec![],
        runs: starts
            .iter()
            .map(|data_offset| RunObject {
                data_offset: *data_offset,
                held_type: 0,
            })
            .collect(),
    }
}

/// A table with one of each kind of held type and of object.
fn full_table() -> ObjectTable {
    ObjectTable {
        held_types: vec![
            HeldType::Scalar(ScalarForm::S16),
            HeldType::Reference,
            HeldType::String {
                char_width: CharWidth::Wide,
                max_length: 10,
            },
            HeldType::Array {
                element: 0,
                count: 3,
                stride: 8,
            },
            HeldType::Structure {
                size: 40,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: 1,
                    },
                    HeldField {
                        offset: 8,
                        held_type: 2,
                    },
                ],
            },
        ],
        slots: vec![
            SlotObject {
                var_index: VarIndex::new(2),
                held_type: 0,
            },
            SlotObject {
                var_index: VarIndex::new(5),
                held_type: 3,
            },
        ],
        runs: vec![
            RunObject {
                data_offset: 0,
                held_type: 3,
            },
            RunObject {
                data_offset: 24,
                held_type: 4,
            },
        ],
    }
}

#[test]
fn object_table_is_empty_when_default_then_true() {
    assert!(ObjectTable::default().is_empty());
}

#[test]
fn object_table_is_empty_when_held_type_then_false() {
    let table = ObjectTable {
        held_types: vec![B32],
        ..Default::default()
    };
    assert!(!table.is_empty());
}

#[test]
fn object_table_write_read_when_every_kind_then_roundtrips() {
    let table = full_table();
    let buf = written(&table);
    assert_eq!(buf.len() as u32, table.section_size());
    assert_eq!(read(&buf).unwrap(), table);
}

#[test]
fn object_table_read_when_truncated_then_io_error() {
    let buf = written(&full_table());
    for len in 0..buf.len() {
        assert!(
            matches!(read(&buf[..len]), Err(ContainerError::Io(_))),
            "a table cut to {len} bytes was read"
        );
    }
}

#[test]
fn object_table_read_when_string_char_width_unknown_then_invalid_char_width() {
    let mut buf = written(&ObjectTable {
        held_types: vec![HeldType::String {
            char_width: CharWidth::Narrow,
            max_length: 4,
        }],
        ..Default::default()
    });
    buf[3] = 3;
    assert!(matches!(
        read(&buf),
        Err(ContainerError::InvalidCharWidth(3))
    ));
}

/// REQ-CF-container-046: The object table is held types, slot objects and
/// run objects, behind a u16, a u16 and a u32 count, after the user FB
/// descriptors.
#[spec_test(REQ_CF_container_046)]
fn container_spec_req_cf_046_object_table_follows_user_fb_descriptors() {
    let section = TypeSection {
        object_table: ObjectTable {
            held_types: vec![B32],
            slots: vec![slot(3)],
            runs: vec![RunObject {
                data_offset: 16,
                held_type: 0,
            }],
        },
        ..Default::default()
    };
    let mut buf = Vec::new();
    section.write_to(&mut buf).unwrap();
    // The three sub-tables ahead of it are a zero count each.
    assert_eq!(&buf[0..6], &[0u8; 6]);
    assert_eq!(
        &buf[6..],
        &[
            1, 0, // one held type
            0, 5, // a scalar, B32
            1, 0, // one slot object
            3, 0, 0, 0, // slot 3, held type 0
            1, 0, 0, 0, // one run object
            16, 0, 0, 0, 0, 0, 0, 0, // byte 16, held type 0, reserved
        ]
    );
    assert_eq!(buf.len() as u32, section.section_size());
    let decoded = TypeSection::read_from(&mut Cursor::new(&buf)).unwrap();
    assert_eq!(decoded.object_table, section.object_table);
}

#[test]
fn type_section_read_when_object_table_missing_then_io_error() {
    // The three sub-tables, each empty, with no object table after them.
    let result = TypeSection::read_from(&mut Cursor::new(&[0u8; 6]));
    assert!(matches!(result, Err(ContainerError::Io(_))));
}

#[test]
fn builder_when_object_table_then_type_section_carries_it() {
    let table = of_slots(vec![slot(0)]);
    let container = ContainerBuilder::new()
        .num_variables(1)
        .object_table(table.clone())
        .build();
    assert_eq!(container.type_section.unwrap().object_table, table);
}

/// REQ-CF-container-047: Each kind of held type has its byte and layout,
/// and any other kind is rejected.
#[spec_test(REQ_CF_container_047)]
fn container_spec_req_cf_047_held_type_kinds() {
    let table = ObjectTable {
        held_types: full_table().held_types,
        ..Default::default()
    };
    let buf = written(&table);
    assert_eq!(
        &buf[..],
        &[
            5, 0, // five held types
            0, 3, // scalar, S16
            1, 0, // reference
            2, 2, 10, 0, // string of 10 two-byte code units
            3, 0, 0, 0, 3, 0, 0, 0, 8, 0, 0, 0, // array: element 0, count 3, stride 8
            4, 0, 2, 0, 40, 0, 0, 0, // structure: two fields, 40 bytes
            0, 0, 0, 0, 1, 0, // field at 0 of held type 1
            8, 0, 0, 0, 2, 0, // field at 8 of held type 2
            0, 0, // no slot objects
            0, 0, 0, 0, // no run objects
        ]
    );

    let mut unknown = buf.clone();
    unknown[2] = 5;
    assert!(matches!(
        read(&unknown),
        Err(ContainerError::InvalidHeldType(5))
    ));
}

/// REQ-CF-container-048: Each scalar form has its byte, and any other form
/// is rejected.
#[spec_test(REQ_CF_container_048)]
fn container_spec_req_cf_048_scalar_forms() {
    let forms = [
        (ScalarForm::Bool, 0u8),
        (ScalarForm::S8, 1),
        (ScalarForm::U8, 2),
        (ScalarForm::S16, 3),
        (ScalarForm::U16, 4),
        (ScalarForm::B32, 5),
        (ScalarForm::B64, 6),
    ];
    for (form, byte) in forms {
        let buf = written(&ObjectTable {
            held_types: vec![HeldType::Scalar(form)],
            ..Default::default()
        });
        assert_eq!(&buf[2..4], &[0, byte]);
        assert_eq!(ScalarForm::from_u8(byte).unwrap(), form);
    }
    assert!(matches!(
        ScalarForm::from_u8(7),
        Err(ContainerError::InvalidHeldType(7))
    ));
}

/// REQ-CF-container-049: A slot object is 4 bytes and a run object 8.
#[spec_test(REQ_CF_container_049)]
fn container_spec_req_cf_049_object_sizes() {
    let table = ObjectTable {
        held_types: vec![],
        slots: vec![SlotObject {
            var_index: VarIndex::new(0x0102),
            held_type: 0x0304,
        }],
        runs: vec![RunObject {
            data_offset: 0x0506_0708,
            held_type: 0x090A,
        }],
    };
    let buf = written(&table);
    assert_eq!(
        &buf[..],
        &[
            0, 0, // no held types
            1, 0, // one slot object
            0x02, 0x01, 0x04, 0x03, // var_index, held_type
            1, 0, 0, 0, // one run object
            0x08, 0x07, 0x06, 0x05, 0x0A, 0x09, 0, 0, // data_offset, held_type, reserved
        ]
    );
}

#[test]
fn object_table_validate_when_full_table_fits_then_ok() {
    // The array's run is bytes 0..24 and the structure's 24..64.
    assert_eq!(full_table().validate(6, 64), Ok(()));
}

#[test]
fn object_table_validate_when_empty_then_ok() {
    assert_eq!(ObjectTable::default().validate(0, 0), Ok(()));
}

/// REQ-CF-container-050: A held type names only types before it.
#[spec_test(REQ_CF_container_050)]
fn container_spec_req_cf_050_held_type_names_only_earlier_types() {
    let itself = one_run(vec![HeldType::Array {
        element: 0,
        count: 1,
        stride: 8,
    }]);
    assert_eq!(
        itself.validate(0, 64),
        Err(ObjectTableDefect::TypeOrder { held_type: 0 })
    );

    let later_field = one_run(vec![
        HeldType::Structure {
            size: 8,
            fields: vec![HeldField {
                offset: 0,
                held_type: 1,
            }],
        },
        B32,
    ]);
    assert_eq!(
        later_field.validate(0, 64),
        Err(ObjectTableDefect::TypeOrder { held_type: 0 })
    );
}

/// REQ-CF-container-051: An array has an element, a stride that holds one,
/// and a size that fits in 32 bits.
#[rstest]
#[case::no_elements(0, 8)]
#[case::stride_smaller_than_element(2, 7)]
#[case::size_overflows(0x2000_0000, 8)]
#[spec_test(REQ_CF_container_051)]
fn container_spec_req_cf_051_array_layout(#[case] count: u32, #[case] stride: u32) {
    let table = one_run(vec![
        B32,
        HeldType::Array {
            element: 0,
            count,
            stride,
        },
    ]);
    assert_eq!(
        table.validate(0, u32::MAX),
        Err(ObjectTableDefect::ArrayLayout { held_type: 1 })
    );
}

#[test]
fn object_table_validate_when_array_stride_larger_than_element_then_ok() {
    let table = one_run(vec![
        B32,
        HeldType::Array {
            element: 0,
            count: 2,
            stride: 16,
        },
    ]);
    assert_eq!(table.validate(0, 32), Ok(()));
}

/// REQ-CF-container-052: The fields of a structure lie in order inside it.
#[rstest]
#[case::field_overlaps_the_one_before(&[0, 4], 16)]
#[case::field_ends_past_the_structure(&[0, 8], 12)]
#[case::field_end_overflows(&[u32::MAX], u32::MAX)]
#[spec_test(REQ_CF_container_052)]
fn container_spec_req_cf_052_structure_layout(#[case] offsets: &[u32], #[case] size: u32) {
    let fields = offsets
        .iter()
        .map(|offset| HeldField {
            offset: *offset,
            held_type: 0,
        })
        .collect();
    let table = one_run(vec![B32, HeldType::Structure { size, fields }]);
    assert_eq!(
        table.validate(0, u32::MAX),
        Err(ObjectTableDefect::StructureLayout { held_type: 1 })
    );
}

/// REQ-CF-container-053: An object names a held type the table has.
#[spec_test(REQ_CF_container_053)]
fn container_spec_req_cf_053_object_names_known_type() {
    let slot_object = ObjectTable {
        held_types: vec![B32],
        slots: vec![SlotObject {
            var_index: VarIndex::new(0),
            held_type: 1,
        }],
        runs: vec![],
    };
    assert_eq!(
        slot_object.validate(1, 0),
        Err(ObjectTableDefect::UnknownType { held_type: 1 })
    );

    let run_object = ObjectTable {
        held_types: vec![B32],
        slots: vec![],
        runs: vec![RunObject {
            data_offset: 0,
            held_type: 2,
        }],
    };
    assert_eq!(
        run_object.validate(0, 64),
        Err(ObjectTableDefect::UnknownType { held_type: 2 })
    );
}

/// REQ-CF-container-054: The slot objects are in the order of their slots,
/// one to a slot, each in the variable table.
#[spec_test(REQ_CF_container_054)]
fn container_spec_req_cf_054_slot_objects_in_order_and_in_range() {
    assert_eq!(of_slots(vec![slot(1), slot(4)]).validate(5, 0), Ok(()));
    assert_eq!(
        of_slots(vec![slot(4), slot(1)]).validate(5, 0),
        Err(ObjectTableDefect::SlotOrder {
            var_index: VarIndex::new(1)
        })
    );
    assert_eq!(
        of_slots(vec![slot(1), slot(1)]).validate(5, 0),
        Err(ObjectTableDefect::SlotOrder {
            var_index: VarIndex::new(1)
        })
    );
    assert_eq!(
        of_slots(vec![slot(1), slot(5)]).validate(5, 0),
        Err(ObjectTableDefect::SlotOutOfRange {
            var_index: VarIndex::new(5)
        })
    );
}

/// REQ-CF-container-055: The run objects are in the order they lie, do not
/// overlap, and end inside the data region.
#[spec_test(REQ_CF_container_055)]
fn container_spec_req_cf_055_run_objects_do_not_overlap_and_are_in_range() {
    assert_eq!(of_runs(&[0, 8, 24]).validate(0, 32), Ok(()));
    assert_eq!(
        of_runs(&[8, 0]).validate(0, 32),
        Err(ObjectTableDefect::RunOrder { data_offset: 0 })
    );
    assert_eq!(
        of_runs(&[0, 4]).validate(0, 32),
        Err(ObjectTableDefect::RunOrder { data_offset: 4 })
    );
    assert_eq!(
        of_runs(&[0, 25]).validate(0, 32),
        Err(ObjectTableDefect::RunOutOfRange { data_offset: 25 })
    );
    assert_eq!(
        of_runs(&[u32::MAX]).validate(0, u32::MAX),
        Err(ObjectTableDefect::RunOutOfRange {
            data_offset: u32::MAX
        })
    );
}

#[rstest]
#[case(ObjectTableDefect::TypeOrder { held_type: 3 }, "held type 3 names a type that is not before it")]
#[case(ObjectTableDefect::ArrayLayout { held_type: 3 }, "held type 3 is an array whose elements do not fit")]
#[case(ObjectTableDefect::StructureLayout { held_type: 3 }, "held type 3 is a structure whose fields do not fit")]
#[case(ObjectTableDefect::UnknownType { held_type: 3 }, "an object names held type 3, which the table lacks")]
#[case(ObjectTableDefect::SlotOrder { var_index: VarIndex::new(3) }, "the object of slot 3 is out of order")]
#[case(ObjectTableDefect::SlotOutOfRange { var_index: VarIndex::new(3) }, "the object of slot 3 is outside the variable table")]
#[case(ObjectTableDefect::RunOrder { data_offset: 3 }, "the run at byte 3 overlaps the one before it")]
#[case(ObjectTableDefect::RunOutOfRange { data_offset: 3 }, "the run at byte 3 ends outside the data region")]
fn object_table_defect_display_when_variant_then_says_what_is_wrong(
    #[case] defect: ObjectTableDefect,
    #[case] expected: &str,
) {
    assert_eq!(defect.to_string(), expected);
}
