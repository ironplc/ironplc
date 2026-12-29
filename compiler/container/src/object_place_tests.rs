//! Tests of the lookups the VM's check of an access through a reference
//! makes in an object table.

use std::vec;
use std::vec::Vec;

use rstest::rstest;

use crate::object_place::{Leaf, ValueForm};
use crate::object_table::{HeldField, HeldType, ObjectTable, RunObject, ScalarForm, SlotObject};
use crate::{CharWidth, ContainerError, VarIndex};

const S16: HeldType = HeldType::Scalar(ScalarForm::S16);
const B32: HeldType = HeldType::Scalar(ScalarForm::B32);
const STRING_10: HeldType = HeldType::String {
    char_width: CharWidth::Narrow,
    max_length: 10,
};

/// A table whose held types are, by index: an `INT`, a `DINT`, a
/// `STRING[10]` (16 bytes), an array of three `DINT`, a structure of an
/// `INT`, a `STRING[10]` and a reference (32 bytes), and an array of two of
/// those structures. Slots 2 and 5 are listed, and so are two runs: the
/// array of structures at byte 16 and the string at byte 96.
fn table() -> ObjectTable {
    ObjectTable {
        held_types: vec![
            S16,
            B32,
            STRING_10,
            HeldType::Array {
                element: 1,
                count: 3,
                stride: 8,
            },
            HeldType::Reference,
            HeldType::Structure {
                size: 32,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: 0,
                    },
                    HeldField {
                        offset: 8,
                        held_type: 2,
                    },
                    HeldField {
                        offset: 24,
                        held_type: 4,
                    },
                ],
            },
            HeldType::Array {
                element: 5,
                count: 2,
                stride: 32,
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
                data_offset: 16,
                held_type: 6,
            },
            RunObject {
                data_offset: 96,
                held_type: 2,
            },
        ],
    }
}

#[rstest]
#[case(ValueForm::Scalar(ScalarForm::Bool), 0)]
#[case(ValueForm::Scalar(ScalarForm::B64), 6)]
#[case(ValueForm::Reference, 7)]
fn value_form_as_u8_when_read_back_then_same_form(#[case] form: ValueForm, #[case] byte: u8) {
    assert_eq!(form.as_u8(), byte);
    assert_eq!(ValueForm::from_u8(byte).unwrap(), form);
}

#[test]
fn value_form_from_u8_when_byte_states_no_form_then_error() {
    assert!(matches!(
        ValueForm::from_u8(8),
        Err(ContainerError::InvalidHeldType(8))
    ));
}

#[test]
fn held_type_value_form_when_scalar_or_reference_then_its_form() {
    assert_eq!(S16.value_form(), Some(ValueForm::Scalar(ScalarForm::S16)));
    assert_eq!(HeldType::Reference.value_form(), Some(ValueForm::Reference));
}

#[test]
fn held_type_value_form_when_string_array_or_structure_then_none() {
    let table = table();
    for held_type in [2, 3, 5] {
        assert_eq!(table.held_types[held_type].value_form(), None);
    }
}

#[test]
fn slot_object_when_slot_listed_then_its_object() {
    let table = table();
    assert_eq!(table.slot_object(VarIndex::new(5)), Some(&table.slots[1]));
}

#[test]
fn slot_object_when_slot_not_listed_then_none() {
    assert_eq!(table().slot_object(VarIndex::new(3)), None);
}

#[rstest]
#[case::first_byte(16, Some(0))]
#[case::last_byte(79, Some(0))]
#[case::second_run(96, Some(1))]
#[case::last_byte_of_second_run(111, Some(1))]
#[case::before_every_run(15, None)]
#[case::between_runs(80, None)]
#[case::after_every_run(112, None)]
fn run_object_when_byte_given_then_the_run_that_holds_it(
    #[case] data_offset: u32,
    #[case] run: Option<usize>,
) {
    let table = table();
    assert_eq!(
        table.run_object(data_offset),
        run.map(|index| &table.runs[index])
    );
}

#[rstest]
#[case::scalar(0, Some(8))]
#[case::string(2, Some(16))]
#[case::array(3, Some(24))]
#[case::structure(5, Some(32))]
#[case::array_of_structures(6, Some(64))]
#[case::no_such_type(7, None)]
fn size_of_when_held_type_given_then_its_bytes(#[case] held_type: u16, #[case] size: Option<u32>) {
    assert_eq!(table().size_of(held_type), size);
}

#[rstest]
#[case::scalar_itself(0, 0, Some((S16, 0)))]
#[case::inside_a_scalar(0, 3, Some((S16, 0)))]
#[case::past_a_scalar(0, 8, None)]
#[case::array_element(3, 16, Some((B32, 16)))]
#[case::inside_an_array_element(3, 17, Some((B32, 16)))]
#[case::past_an_array(3, 24, None)]
#[case::structure_field(5, 0, Some((S16, 0)))]
#[case::string_field(5, 8, Some((STRING_10, 8)))]
#[case::inside_a_string_field(5, 23, Some((STRING_10, 8)))]
#[case::reference_field(5, 24, Some((HeldType::Reference, 24)))]
#[case::field_of_second_element(6, 40, Some((STRING_10, 40)))]
#[case::past_an_array_of_structures(6, 64, None)]
#[case::no_such_type(7, 0, None)]
fn leaf_at_when_byte_given_then_the_value_that_holds_it(
    #[case] held_type: u16,
    #[case] offset: u32,
    #[case] leaf: Option<(HeldType, u32)>,
) {
    let table = table();
    let found = table
        .leaf_at(held_type, offset)
        .map(|Leaf { held, start }| (held.clone(), start));
    assert_eq!(found, leaf);
}

#[test]
fn leaf_at_when_byte_between_fields_then_none() {
    let table = ObjectTable {
        held_types: vec![
            S16,
            HeldType::Structure {
                size: 24,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: 0,
                    },
                    HeldField {
                        offset: 16,
                        held_type: 0,
                    },
                ],
            },
        ],
        slots: vec![],
        runs: vec![],
    };
    assert_eq!(table.leaf_at(1, 8), None);
}

#[test]
fn leaf_at_when_array_has_no_stride_then_none() {
    let table = ObjectTable {
        held_types: vec![
            S16,
            HeldType::Array {
                element: 0,
                count: 2,
                stride: 0,
            },
        ],
        slots: vec![],
        runs: vec![],
    };
    assert_eq!(table.leaf_at(1, 0), None);
}

#[test]
fn leaf_at_when_type_names_itself_then_none() {
    let table = ObjectTable {
        held_types: vec![HeldType::Array {
            element: 0,
            count: 2,
            stride: 8,
        }],
        slots: vec![],
        runs: vec![],
    };
    assert_eq!(table.leaf_at(0, 0), None);
}

#[rstest]
#[case::whole_structure(5, 0, 32, true)]
#[case::its_first_field(5, 0, 8, true)]
#[case::its_string(5, 8, 16, true)]
#[case::its_last_field(5, 24, 8, true)]
#[case::one_element_of_two(6, 32, 32, true)]
#[case::no_bytes(5, 8, 0, true)]
#[case::ends_inside_the_string(5, 0, 16, false)]
#[case::starts_inside_the_string(5, 16, 16, false)]
#[case::past_the_end(5, 24, 16, false)]
#[case::starts_past_the_end(5, 32, 0, false)]
#[case::count_overflows(5, 8, u32::MAX, false)]
#[case::no_such_type(7, 0, 8, false)]
fn holds_whole_when_bytes_given_then_whether_no_value_is_cut(
    #[case] held_type: u16,
    #[case] offset: u32,
    #[case] count: u32,
    #[case] whole: bool,
) {
    assert_eq!(table().holds_whole(held_type, offset, count), whole);
}

/// An array of two `STRING[5]` is 22 bytes, and the field after it starts
/// at the next multiple of 8. Bytes that end between the two cut no value,
/// so a copy of the whole array is whole. Bytes that start there are not.
#[rstest]
#[case::the_array_of_strings(8, 22, true)]
#[case::one_string_of_it(8, 11, true)]
#[case::into_the_gap(8, 23, true)]
#[case::up_to_the_next_field(8, 24, true)]
#[case::into_the_next_field(8, 25, false)]
#[case::inside_the_second_string(8, 12, false)]
#[case::from_the_gap(30, 2, false)]
fn holds_whole_when_bytes_end_between_fields_then_no_value_is_cut(
    #[case] offset: u32,
    #[case] count: u32,
    #[case] whole: bool,
) {
    let table = ObjectTable {
        held_types: vec![
            B32,
            HeldType::String {
                char_width: CharWidth::Narrow,
                max_length: 5,
            },
            HeldType::Array {
                element: 1,
                count: 2,
                stride: 11,
            },
            HeldType::Structure {
                size: 40,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: 0,
                    },
                    HeldField {
                        offset: 8,
                        held_type: 2,
                    },
                    HeldField {
                        offset: 32,
                        held_type: 0,
                    },
                ],
            },
        ],
        slots: vec![],
        runs: vec![],
    };

    assert_eq!(table.holds_whole(3, offset, count), whole);
}

/// The bytes the strings found by `strings_in` start at.
fn string_starts(table: &ObjectTable, held_type: u16, offset: u32, count: u32) -> Vec<u32> {
    table
        .strings_in(held_type, offset, count)
        .map(|leaf| {
            assert_eq!(leaf.held, &STRING_10);
            leaf.start
        })
        .collect()
}

#[rstest]
#[case::string_itself(2, 0, 16, vec![0])]
#[case::structure(5, 0, 32, vec![8])]
#[case::only_the_field_before_the_string(5, 0, 8, vec![])]
#[case::only_the_field_after_the_string(5, 24, 8, vec![])]
#[case::each_element_of_an_array(6, 0, 64, vec![8, 40])]
#[case::second_element_only(6, 32, 32, vec![40])]
#[case::array_of_scalars(3, 0, 24, vec![])]
#[case::scalar(0, 0, 8, vec![])]
#[case::no_bytes(5, 8, 0, vec![])]
#[case::starts_inside_the_string(5, 9, 23, vec![])]
#[case::count_overflows(5, 8, u32::MAX, vec![8])]
#[case::past_the_value(5, 32, 64, vec![])]
#[case::no_such_type(7, 0, 8, vec![])]
fn strings_in_when_bytes_given_then_each_string_that_starts_in_them(
    #[case] held_type: u16,
    #[case] offset: u32,
    #[case] count: u32,
    #[case] starts: Vec<u32>,
) {
    assert_eq!(string_starts(&table(), held_type, offset, count), starts);
}

/// An array of values that hold no string is passed over whole, and a
/// gap between two fields too, so the string after them is still found.
#[test]
fn strings_in_when_string_follows_values_with_none_and_a_gap_then_found() {
    let table = ObjectTable {
        held_types: vec![
            S16,
            B32,
            STRING_10,
            // Two numbers in 16 bytes.
            HeldType::Structure {
                size: 16,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: 0,
                    },
                    HeldField {
                        offset: 8,
                        held_type: 1,
                    },
                ],
            },
            HeldType::Array {
                element: 3,
                count: 1000,
                stride: 16,
            },
            // The array, a gap of 8 bytes, a string, a gap of 8 bytes and
            // a number.
            HeldType::Structure {
                size: 16_048,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: 4,
                    },
                    HeldField {
                        offset: 16_008,
                        held_type: 2,
                    },
                    HeldField {
                        offset: 16_032,
                        held_type: 1,
                    },
                ],
            },
            HeldType::Array {
                element: 5,
                count: 2,
                stride: 16_056,
            },
        ],
        slots: vec![],
        runs: vec![],
    };

    assert_eq!(string_starts(&table, 5, 0, 16_048), vec![16_008]);
    assert_eq!(
        string_starts(&table, 6, 0, 2 * 16_056),
        vec![16_008, 16_056 + 16_008]
    );
    // From inside the array of numbers, and from the gap before the string.
    assert_eq!(string_starts(&table, 5, 24, 16_024), vec![16_008]);
    assert_eq!(string_starts(&table, 5, 16_004, 44), vec![16_008]);
}

/// A gap after a structure that is a field of another is passed over in
/// one step, however wide: the string after it is found, and the search
/// looks at a handful of bytes, not at each byte of the gap.
#[test]
fn strings_in_when_gap_follows_nested_structure_then_passed_over_whole() {
    const GAP_END: u32 = 1 << 30;
    let table = ObjectTable {
        held_types: vec![
            S16,
            STRING_10,
            HeldType::Structure {
                size: 16,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: 0,
                    },
                    HeldField {
                        offset: 8,
                        held_type: 0,
                    },
                ],
            },
            HeldType::Structure {
                size: GAP_END + 16,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: 2,
                    },
                    HeldField {
                        offset: GAP_END,
                        held_type: 1,
                    },
                ],
            },
        ],
        slots: vec![],
        runs: vec![],
    };

    assert_eq!(string_starts(&table, 3, 0, GAP_END + 16), vec![GAP_END]);
    assert_eq!(string_starts(&table, 3, 16, GAP_END), vec![GAP_END]);
}

/// A table that was not validated ends the search: an array with no
/// stride, a structure with no fields, and a type that names itself.
#[rstest]
#[case::array_with_no_stride(HeldType::Array { element: 0, count: 4, stride: 0 })]
#[case::structure_with_no_fields(HeldType::Structure { size: 64, fields: vec![] })]
#[case::array_of_itself(HeldType::Array { element: 1, count: 4, stride: 16 })]
#[case::structure_of_itself(HeldType::Structure {
    size: 64,
    fields: vec![HeldField { offset: 0, held_type: 1 }],
})]
fn strings_in_when_table_not_valid_then_ends_with_none(#[case] held: HeldType) {
    // The type by itself, and as the one field of a structure, where the
    // search comes down to it whatever size it has.
    let table = ObjectTable {
        held_types: vec![
            STRING_10,
            held,
            HeldType::Structure {
                size: 64,
                fields: vec![HeldField {
                    offset: 0,
                    held_type: 1,
                }],
            },
        ],
        slots: vec![],
        runs: vec![],
    };

    assert_eq!(string_starts(&table, 1, 0, 64), Vec::<u32>::new());
    assert_eq!(string_starts(&table, 2, 0, 64), Vec::<u32>::new());
}
