//! VM tests for `STR_LOAD_ARRAY_DEREF` and `STR_STORE_ARRAY_DEREF`: a
//! string element read or written through the reference a variable holds,
//! a data-region reference or a variable reference, after the check every
//! access through a reference makes against the variable the reference
//! names (`specs/design/pointer-memory-model.md`, "The check").

use crate::common::VmBuffers;
use ironplc_container::opcode;
use ironplc_container::reference::data_region_reference;
use ironplc_container::{
    CharWidth, Container, ContainerBuilder, FieldType, FunctionId, HeldType, ObjectTable,
    RunObject, ScalarForm, SlotObject, VarIndex,
};
use ironplc_vm::error::Trap;
use rstest::rstest;
use spec_test_macro::spec_test;
use std::time::Duration;

/// The capacity of each element of the array the tests reach.
const MAX_LEN: u16 = 5;
/// The byte distance between the elements: a header, then the characters.
const STRIDE: usize = 6 + MAX_LEN as usize;

/// Where the data region holds an array of two 32-bit values, after the
/// strings: a variable that holds no string.
const NUMBERS_OFFSET: u32 = 2 * STRIDE as u32;

/// The variables a reference can name: the array of two strings, each of
/// the capacity `capacity`, by the slot that holds its offset and by its
/// run, and the array of numbers after it.
fn objects(capacity: u16) -> ObjectTable {
    ObjectTable {
        held_types: vec![
            HeldType::String {
                char_width: CharWidth::Narrow,
                max_length: capacity,
            },
            HeldType::Array {
                element: 0,
                count: 2,
                stride: STRIDE as u32,
            },
            HeldType::Scalar(ScalarForm::B32),
            HeldType::Array {
                element: 2,
                count: 2,
                stride: 8,
            },
        ],
        slots: vec![SlotObject {
            var_index: VarIndex::new(0),
            held_type: 1,
        }],
        runs: vec![
            RunObject {
                data_offset: 0,
                held_type: 1,
            },
            RunObject {
                data_offset: NUMBERS_OFFSET,
                held_type: 3,
            },
        ],
    }
}

/// A container with a two-element `STRING[5]` array at data offset 0, whose
/// base offset variable 0 holds, and the reference `reference` in variable
/// 1, which the scan function `bytecode` follows. The constant pool is
/// `i32_constants`, then `str_constants`, then the base offset and the
/// reference. The object table lists the array as the descriptor has it.
fn deref_container(
    bytecode: &[u8],
    reference: u64,
    i32_constants: &[i32],
    str_constants: &[&[u8]],
) -> Container {
    deref_container_holding(
        objects(MAX_LEN),
        bytecode,
        reference,
        i32_constants,
        str_constants,
    )
}

/// As [`deref_container`], with the object table `table`.
fn deref_container_holding(
    table: ObjectTable,
    bytecode: &[u8],
    reference: u64,
    i32_constants: &[i32],
    str_constants: &[&[u8]],
) -> Container {
    let base_index = (i32_constants.len() + str_constants.len()) as u16;
    let base = base_index.to_le_bytes();
    let reference_index = (base_index + 1).to_le_bytes();
    #[rustfmt::skip]
    let init_bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, base[0], base[1],
        opcode::STORE_VAR_I32, 0x00, 0x00,
        opcode::LOAD_CONST_I64, reference_index[0], reference_index[1],
        opcode::STORE_VAR_I64, 0x01, 0x00,
        opcode::RET_VOID,
    ];
    let mut builder = ContainerBuilder::new()
        .num_variables(2)
        .data_region_bytes(64)
        .num_temp_bufs(4)
        .max_temp_buf_bytes(64)
        .object_table(table);
    for &c in i32_constants {
        builder = builder.add_i32_constant(c);
    }
    for s in str_constants {
        builder = builder.add_str_constant(s);
    }
    builder = builder
        .add_i32_constant(0)
        .add_i64_constant(reference as i64);
    builder.add_array_descriptor(FieldType::String as u8, 2, MAX_LEN);
    builder
        .add_function(FunctionId::new(0), &init_bytecode, 1, 2, 0)
        .add_function(FunctionId::new(1), bytecode, 16, 2, 0)
        .init_function_id(FunctionId::new(0))
        .entry_function_id(FunctionId::new(1))
        .max_call_depth(1)
        .build()
}

/// Writes a narrow string element of capacity `MAX_LEN` holding `text` at
/// `offset` of the data region.
fn write_element(data_region: &mut [u8], offset: usize, text: &[u8]) {
    data_region[offset..offset + 2].copy_from_slice(&MAX_LEN.to_le_bytes());
    data_region[offset + 2..offset + 4].copy_from_slice(&(text.len() as u16).to_le_bytes());
    data_region[offset + 4..offset + 6].copy_from_slice(&1u16.to_le_bytes());
    data_region[offset + 6..offset + 6 + text.len()].copy_from_slice(text);
}

/// A data-region reference to the array's first element, and a variable
/// reference to the variable that holds the array's base offset, both
/// reach element 1.
#[rstest]
#[case::data_region_reference(data_region_reference(0))]
#[case::variable_reference(0)]
fn execute_when_str_load_array_deref_then_loads_referenced_element(#[case] reference: u64) {
    // Load element 1 through the reference, and store it into element 0.
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x00, 0x00,                       // index 1
        opcode::STR_LOAD_ARRAY_DEREF, 0x01, 0x00, 0x00, 0x00,
        opcode::LOAD_CONST_I32, 0x01, 0x00,                       // index 0
        opcode::STR_STORE_ARRAY_ELEM, 0x00, 0x00, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    let c = deref_container(&bytecode, reference, &[1, 0], &[]);
    let mut b = VmBuffers::from_container(&c);
    write_element(&mut b.data_region, 0, b"");
    write_element(&mut b.data_region, STRIDE, b"ABC");
    {
        let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
        vm.run_round(Duration::ZERO).unwrap();
    }

    assert_eq!(&b.data_region[2..4], &[3, 0]);
    assert_eq!(&b.data_region[6..9], b"ABC");
}

/// A store through a reference writes the referenced element, truncated to
/// the descriptor's capacity, and leaves the other element as it was.
#[test]
fn execute_when_str_store_array_deref_then_writes_referenced_element_truncated() {
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_STR, 0x01, 0x00,                       // "abcdefgh"
        opcode::LOAD_CONST_I32, 0x00, 0x00,                       // index 1
        opcode::STR_STORE_ARRAY_DEREF, 0x01, 0x00, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    let c = deref_container(&bytecode, data_region_reference(0), &[1], &[b"abcdefgh"]);
    let mut b = VmBuffers::from_container(&c);
    write_element(&mut b.data_region, 0, b"xy");
    write_element(&mut b.data_region, STRIDE, b"");
    {
        let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
        vm.run_round(Duration::ZERO).unwrap();
    }

    assert_eq!(&b.data_region[STRIDE + 2..STRIDE + 4], &[5, 0]);
    assert_eq!(&b.data_region[STRIDE + 6..STRIDE + 11], b"abcde");
    assert_eq!(&b.data_region[2..4], &[2, 0]);
    assert_eq!(&b.data_region[6..8], b"xy");
}

/// REQ-RT-vm-002: a store through a reference stops at the capacity the
/// string it reaches declares in its own header, when that is less than the
/// capacity the storing instruction's descriptor declares.
#[spec_test(REQ_RT_vm_002)]
fn execute_when_str_store_array_deref_reaches_shorter_string_then_stops_at_its_capacity() {
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_STR, 0x01, 0x00,                       // "abcdefgh"
        opcode::LOAD_CONST_I32, 0x00, 0x00,                       // index 0
        opcode::STR_STORE_ARRAY_DEREF, 0x01, 0x00, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    let c = deref_container(&bytecode, data_region_reference(0), &[0], &[b"abcdefgh"]);
    let mut b = VmBuffers::from_container(&c);
    // A string of capacity 3 where the descriptor declares 5, and what
    // follows it in the data region.
    const CAPACITY: u16 = 3;
    let after = 6 + CAPACITY as usize;
    b.data_region[0..2].copy_from_slice(&CAPACITY.to_le_bytes());
    b.data_region[4..6].copy_from_slice(&1u16.to_le_bytes());
    b.data_region[after..after + 4].copy_from_slice(&[0xEE; 4]);
    {
        let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
        vm.run_round(Duration::ZERO).unwrap();
    }

    assert_eq!(&b.data_region[0..2], &CAPACITY.to_le_bytes());
    assert_eq!(&b.data_region[2..4], &CAPACITY.to_le_bytes());
    assert_eq!(&b.data_region[6..after], b"abc");
    assert_eq!(&b.data_region[after..after + 4], &[0xEE; 4]);
}

#[test]
fn execute_when_str_load_array_deref_of_null_then_null_dereference() {
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x00, 0x00,                       // index 0
        opcode::STR_LOAD_ARRAY_DEREF, 0x01, 0x00, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    let c = deref_container(&bytecode, u64::MAX, &[0], &[]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    assert_eq!(
        vm.run_round(Duration::ZERO).unwrap_err().trap,
        Trap::NullDereference
    );
}

/// An index outside the array traps, naming the reference variable, as
/// `LOAD_ARRAY_DEREF` does.
#[test]
fn execute_when_str_store_array_deref_index_past_end_then_out_of_bounds() {
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_STR, 0x01, 0x00,                       // "ab"
        opcode::LOAD_CONST_I32, 0x00, 0x00,                       // index 2
        opcode::STR_STORE_ARRAY_DEREF, 0x01, 0x00, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    let c = deref_container(&bytecode, data_region_reference(0), &[2], &[b"ab"]);
    let mut b = VmBuffers::from_container(&c);
    let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();

    assert_eq!(
        vm.run_round(Duration::ZERO).unwrap_err().trap,
        Trap::ArrayIndexOutOfBounds {
            var_index: VarIndex::new(1),
            index: 2,
            total_elements: 2,
        }
    );
}

/// A scan that loads element 0 through the reference and stores it into
/// element 1 directly. Constant 0 is the index 0 and constant 1 the index 1.
fn load_through_reference() -> Vec<u8> {
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_I32, 0x00, 0x00,                       // index 0
        opcode::STR_LOAD_ARRAY_DEREF, 0x01, 0x00, 0x00, 0x00,
        opcode::LOAD_CONST_I32, 0x01, 0x00,                       // index 1
        opcode::STR_STORE_ARRAY_ELEM, 0x00, 0x00, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    bytecode
}

/// A scan that stores the string constant through the reference into
/// element 0. Constant 0 is the index 0 and constant 2 the string.
fn store_through_reference() -> Vec<u8> {
    #[rustfmt::skip]
    let bytecode: Vec<u8> = vec![
        opcode::LOAD_CONST_STR, 0x02, 0x00,                       // "abcdefgh"
        opcode::LOAD_CONST_I32, 0x00, 0x00,                       // index 0
        opcode::STR_STORE_ARRAY_DEREF, 0x01, 0x00, 0x00, 0x00,
        opcode::RET_VOID,
    ];
    bytecode
}

/// What one round of `bytecode` traps with, following `reference` to the
/// strings `table` lists, and the data region it leaves. The data region
/// starts as two strings, `'xy'` and `'ABCDE'`, then zeroes.
fn run_holding(table: ObjectTable, bytecode: &[u8], reference: u64) -> (Option<Trap>, Vec<u8>) {
    run_from(&initial_data(), table, bytecode, reference)
}

/// As [`run_holding`], with the data region starting as `data`.
fn run_from(
    data: &[u8],
    table: ObjectTable,
    bytecode: &[u8],
    reference: u64,
) -> (Option<Trap>, Vec<u8>) {
    let c = deref_container_holding(table, bytecode, reference, &[0, 1], &[b"abcdefgh"]);
    let mut b = VmBuffers::from_container(&c);
    b.data_region.copy_from_slice(data);
    let trap = {
        let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
        vm.run_round(Duration::ZERO).err().map(|fault| fault.trap)
    };
    (trap, b.data_region.to_vec())
}

/// The data region [`run_holding`] starts from.
fn initial_data() -> Vec<u8> {
    let mut data = vec![0u8; 64];
    write_element(&mut data, 0, b"xy");
    write_element(&mut data, STRIDE, b"ABCDE");
    data
}

/// A reference that names no variable on the object table traps, and no
/// string is read or written: a variable the table does not list, a byte no
/// listed run holds, and a value of neither form.
#[rstest]
#[case::unlisted_variable(1)]
#[case::unlisted_byte(data_region_reference(NUMBERS_OFFSET + 16))]
#[case::bit_above_the_tag(1 << 33)]
fn execute_when_str_array_deref_names_no_variable_then_invalid_reference(#[case] reference: u64) {
    for bytecode in [load_through_reference(), store_through_reference()] {
        let (trap, data) = run_holding(objects(MAX_LEN), &bytecode, reference);

        assert_eq!(trap, Some(Trap::InvalidReference(reference)));
        assert_eq!(data, initial_data());
    }
}

/// REQ-PMM-vm-005: a reference to a byte where the variable holds no
/// string traps, and nothing is read or written: a byte inside a string,
/// and a variable that holds numbers.
#[spec_test(REQ_PMM_vm_005)]
#[rstest]
#[case::inside_a_string(data_region_reference(6), 6)]
#[case::numbers(data_region_reference(NUMBERS_OFFSET), 0)]
fn execute_when_str_array_deref_reaches_no_string_then_access_does_not_fit(
    #[case] reference: u64,
    #[case] offset: u32,
) {
    for bytecode in [load_through_reference(), store_through_reference()] {
        let (trap, data) = run_holding(objects(MAX_LEN), &bytecode, reference);

        assert_eq!(trap, Some(Trap::AccessDoesNotFit { reference, offset }));
        assert_eq!(data, initial_data());
    }
}

/// REQ-PMM-vm-010: the copy goes by the width of a code unit the string's
/// own header states, so a header that states another encoding than the
/// table records, or none, traps, and nothing is read or written. A wide
/// header on a narrow string would carry a store past the variable.
#[spec_test(REQ_PMM_vm_010)]
#[rstest]
#[case::wide(2)]
#[case::none(0)]
#[case::no_encoding(7)]
#[case::narrow_in_the_low_byte_only(0x0101)]
fn execute_when_str_array_deref_header_states_other_encoding_then_access_does_not_fit(
    #[case] char_width: u16,
    #[values(data_region_reference(0), 0)] reference: u64,
) {
    let mut data = initial_data();
    data[4..6].copy_from_slice(&char_width.to_le_bytes());

    for bytecode in [load_through_reference(), store_through_reference()] {
        let (trap, after) = run_from(&data, objects(MAX_LEN), &bytecode, reference);

        assert_eq!(
            trap,
            Some(Trap::AccessDoesNotFit {
                reference,
                offset: 0
            })
        );
        assert_eq!(after, data);
    }
}

/// A string of another encoding than the descriptor's does not fit.
#[test]
fn execute_when_str_array_deref_reaches_other_encoding_then_access_does_not_fit() {
    let mut table = objects(MAX_LEN);
    table.held_types[0] = HeldType::String {
        char_width: CharWidth::Wide,
        max_length: 2,
    };
    let reference = data_region_reference(0);

    let (trap, data) = run_holding(table, &store_through_reference(), reference);

    assert_eq!(
        trap,
        Some(Trap::AccessDoesNotFit {
            reference,
            offset: 0
        })
    );
    assert_eq!(data, initial_data());
}

/// An access reaches no more code units than the variable's own string
/// holds, as the object table records it, whatever the descriptor and the
/// string's header say: a store stops there, and a load reads no further.
#[test]
fn execute_when_str_array_deref_reaches_shorter_variable_then_stops_at_its_capacity() {
    const CAPACITY: u16 = 3;
    let reference = data_region_reference(0);

    let (trap, stored) = run_holding(objects(CAPACITY), &store_through_reference(), reference);
    assert_eq!(trap, None);
    assert_eq!(&stored[2..4], &CAPACITY.to_le_bytes());
    assert_eq!(&stored[6..9], b"abc");
    assert_eq!(&stored[9..], &initial_data()[9..]);

    // Element 0 holds 'xy'. Its header is made to claim five code units,
    // which reach past the three the variable holds.
    let c = deref_container_holding(
        objects(CAPACITY),
        &load_through_reference(),
        reference,
        &[0, 1],
        &[b"abcdefgh"],
    );
    let mut b = VmBuffers::from_container(&c);
    write_element(&mut b.data_region, 0, b"xyzzy");
    write_element(&mut b.data_region, STRIDE, b"");
    {
        let mut vm = crate::common::load_and_start(&c, &mut b).unwrap();
        vm.run_round(Duration::ZERO).unwrap();
    }
    assert_eq!(
        &b.data_region[STRIDE + 2..STRIDE + 4],
        &CAPACITY.to_le_bytes()
    );
    assert_eq!(&b.data_region[STRIDE + 6..STRIDE + 9], b"xyz");
}
