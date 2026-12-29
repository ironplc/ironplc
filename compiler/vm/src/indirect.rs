//! Following a reference, and making a reference to an element.
//!
//! A reference names a slot of the variable table or an 8-byte slot of the
//! data region (`ironplc_container::reference`). Every instruction that
//! follows one finds what it names here:
//!
//! - `LOAD_INDIRECT` and `STORE_INDIRECT` read and write the value either
//!   form names ([`load`], [`store`]).
//! - `LOAD_ARRAY_DEREF` and `STORE_ARRAY_DEREF` reach an element of the
//!   array a variable reference names ([`referenced_variable`],
//!   [`referenced_element_offset`]).
//! - `STR_LOAD_ARRAY_DEREF`, `STR_STORE_ARRAY_DEREF` and `COPY_REGION_DEREF`
//!   start from the data offset of what either form names
//!   ([`referenced_data_offset`]).
//!
//! `REF_ELEM` makes the data-region reference to an element of an array or
//! a field of a structure, so a `VAR_IN_OUT` parameter refers to the
//! caller's element in place (`specs/design/var-in-out-parameters.md`,
//! "References").

use ironplc_container::{reference, ArrayDescriptor, Slot, VarIndex, SLOT_BYTES};

use crate::error::Trap;
use crate::variable_table::{VariableScope, VariableTable};

/// Where the value a reference names is.
enum Target {
    /// A slot of the variable table.
    Variable(VarIndex),
    /// The 8-byte slot at this byte of the data region.
    Data(usize),
}

/// Where the value `reference` names is. The null reference traps, and so
/// does a value of neither form. A variable reference is checked against
/// `entry_scope`, the program instance's scope rather than the frame's: it
/// names a variable in a caller's frame, which the callee's own scope does
/// not cover, while another program instance's partition stays out of
/// reach. A data-region reference is checked against the data region, whose
/// length is `data_len`.
fn target(entry_scope: &VariableScope, reference: Slot, data_len: usize) -> Result<Target, Trap> {
    if reference.is_null_ref() {
        return Err(Trap::NullDereference);
    }
    if let Some(offset) = reference::data_region_offset(reference.as_u64()) {
        let end = (offset as usize)
            .checked_add(SLOT_BYTES as usize)
            .ok_or(Trap::DataRegionOutOfBounds(offset))?;
        if end > data_len {
            return Err(Trap::DataRegionOutOfBounds(offset));
        }
        return Ok(Target::Data(offset as usize));
    }
    named_variable(entry_scope, reference).map(Target::Variable)
}

/// The variable `reference`, which is neither null nor a data-region
/// reference, names. A value that is no variable index traps, and so does a
/// variable outside `entry_scope`, the program instance's.
fn named_variable(entry_scope: &VariableScope, reference: Slot) -> Result<VarIndex, Trap> {
    let index = reference
        .as_var_index()
        .ok_or(Trap::InvalidVariableIndex(VarIndex::new(u16::MAX)))?;
    entry_scope.check_access(index)?;
    Ok(index)
}

/// The reference the slot of `ref_var_index` holds, which `scope`, the
/// current frame's, must cover. The null reference traps.
fn held_reference(
    scope: &VariableScope,
    variables: &VariableTable,
    ref_var_index: VarIndex,
) -> Result<Slot, Trap> {
    scope.check_access(ref_var_index)?;
    let reference = variables.load(ref_var_index)?;
    if reference.is_null_ref() {
        return Err(Trap::NullDereference);
    }
    Ok(reference)
}

/// The variable the reference in `ref_var_index`'s slot names, as
/// `LOAD_ARRAY_DEREF` and `STORE_ARRAY_DEREF` follow one: an array's
/// variable, whose slot holds the array's data offset. The null reference
/// traps, and so does a value that is no variable index, a data-region
/// reference among them.
///
/// `scope` is the current frame's, which must cover `ref_var_index`;
/// `entry_scope` is the program instance's, which must cover the variable
/// named. The target is checked against the instance's scope rather than
/// the frame's for the reason [`target`] gives: the reference names a
/// variable in a caller's frame, while another instance's partition stays
/// out of reach.
pub(crate) fn referenced_variable(
    scope: &VariableScope,
    entry_scope: &VariableScope,
    variables: &VariableTable,
    ref_var_index: VarIndex,
) -> Result<VarIndex, Trap> {
    let reference = held_reference(scope, variables, ref_var_index)?;
    named_variable(entry_scope, reference)
}

/// The data offset of what the reference in `ref_var_index`'s slot refers
/// to: the offset a data-region reference names, or the offset the slot of
/// the variable a variable reference names holds. The null reference traps,
/// and so does a value of neither form.
///
/// `scope` and `entry_scope` are checked as [`referenced_variable`] checks
/// them.
pub(crate) fn referenced_data_offset(
    scope: &VariableScope,
    entry_scope: &VariableScope,
    variables: &VariableTable,
    ref_var_index: VarIndex,
) -> Result<usize, Trap> {
    let reference = held_reference(scope, variables, ref_var_index)?;
    if let Some(offset) = reference::data_region_offset(reference.as_u64()) {
        return Ok(offset as usize);
    }
    let target = named_variable(entry_scope, reference)?;
    Ok(variables.load(target)?.as_i32() as u32 as usize)
}

/// The byte of the data region where element `index` of the array whose
/// data offset the slot of `target` holds starts, for `LOAD_ARRAY_DEREF`
/// and `STORE_ARRAY_DEREF`. The index is checked against `descriptor`, and
/// the element's 8-byte slot against the data region, whose length is
/// `data_len`.
pub(crate) fn referenced_element_offset(
    variables: &VariableTable,
    target: VarIndex,
    descriptor: &ArrayDescriptor,
    index: i64,
    data_len: usize,
) -> Result<usize, Trap> {
    if index < 0 || index >= i64::from(descriptor.total_elements) {
        return Err(Trap::ArrayIndexOutOfBounds {
            var_index: target,
            index: index as i32,
            total_elements: descriptor.total_elements,
        });
    }
    // Double indirection: the slot of the array's variable holds the
    // array's data offset.
    let data_offset = variables.load(target)?.as_i32() as u32 as usize;
    let byte_offset = data_offset + index as u32 as usize * SLOT_BYTES as usize;
    if byte_offset + SLOT_BYTES as usize > data_len {
        return Err(Trap::DataRegionOutOfBounds(byte_offset as u32));
    }
    Ok(byte_offset)
}

/// The value `reference` names (`LOAD_INDIRECT`).
pub(crate) fn load(
    entry_scope: &VariableScope,
    variables: &VariableTable,
    data_region: &[u8],
    reference: Slot,
) -> Result<Slot, Trap> {
    match target(entry_scope, reference, data_region.len())? {
        Target::Variable(index) => variables.load(index),
        Target::Data(offset) => {
            let mut buf = [0u8; SLOT_BYTES as usize];
            buf.copy_from_slice(&data_region[offset..offset + SLOT_BYTES as usize]);
            Ok(Slot::from_i64(i64::from_le_bytes(buf)))
        }
    }
}

/// Stores `value` in what `reference` names (`STORE_INDIRECT`).
pub(crate) fn store(
    entry_scope: &VariableScope,
    variables: &mut VariableTable,
    data_region: &mut [u8],
    reference: Slot,
    value: Slot,
) -> Result<(), Trap> {
    match target(entry_scope, reference, data_region.len())? {
        Target::Variable(index) => variables.store(index, value),
        Target::Data(offset) => {
            data_region[offset..offset + SLOT_BYTES as usize]
                .copy_from_slice(&value.as_i64().to_le_bytes());
            Ok(())
        }
    }
}

/// The data-region reference to element `index` of the array or structure
/// whose data offset the slot of `var_index` holds, as `descriptor` lays it
/// out (`REF_ELEM`). The index is checked against the descriptor as
/// `LOAD_ARRAY` checks it, and the variable against `scope`, the frame's.
pub(crate) fn element(
    scope: &VariableScope,
    variables: &VariableTable,
    var_index: VarIndex,
    descriptor: &ArrayDescriptor,
    index: i64,
) -> Result<Slot, Trap> {
    if index < 0 || index >= i64::from(descriptor.total_elements) {
        return Err(Trap::ArrayIndexOutOfBounds {
            var_index,
            index: index as i32,
            total_elements: descriptor.total_elements,
        });
    }
    scope.check_access(var_index)?;
    let base = variables.load(var_index)?.as_i32() as u32;
    let offset = u32::try_from(index)
        .ok()
        .and_then(|index| index.checked_mul(descriptor.element_stride()))
        .and_then(|bytes| base.checked_add(bytes))
        .ok_or(Trap::DataRegionOutOfBounds(base))?;
    Ok(Slot::from_u64(reference::data_region_reference(offset)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_container::FieldType;

    fn slots(values: &[i64]) -> Vec<Slot> {
        values.iter().map(|value| Slot::from_i64(*value)).collect()
    }

    #[test]
    fn load_when_data_region_reference_then_slot_value() {
        let mut backing = slots(&[]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        let mut data = [0u8; 16];
        data[8..16].copy_from_slice(&(-7i64).to_le_bytes());
        let reference = Slot::from_u64(reference::data_region_reference(8));
        assert_eq!(load(&scope, &table, &data, reference).unwrap().as_i64(), -7);
    }

    #[test]
    fn load_when_variable_reference_then_variable_value() {
        let mut backing = slots(&[0, 42]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        let data = [0u8; 8];
        assert_eq!(
            load(&scope, &table, &data, Slot::from_i64(1))
                .unwrap()
                .as_i64(),
            42
        );
    }

    #[test]
    fn load_when_data_region_reference_past_end_then_trap() {
        let mut backing = slots(&[]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        let data = [0u8; 16];
        let reference = Slot::from_u64(reference::data_region_reference(9));
        assert_eq!(
            load(&scope, &table, &data, reference),
            Err(Trap::DataRegionOutOfBounds(9))
        );
    }

    #[test]
    fn load_when_null_reference_then_trap() {
        let mut backing = slots(&[]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        assert_eq!(
            load(&scope, &table, &[], Slot::null_ref()),
            Err(Trap::NullDereference)
        );
    }

    #[test]
    fn store_when_data_region_reference_then_writes_slot() {
        let mut backing = slots(&[]);
        let mut table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        let mut data = [0u8; 16];
        let reference = Slot::from_u64(reference::data_region_reference(8));
        store(&scope, &mut table, &mut data, reference, Slot::from_i64(5)).unwrap();
        assert_eq!(&data[8..16], &5i64.to_le_bytes());
        assert_eq!(&data[0..8], &[0u8; 8]);
    }

    #[test]
    fn store_when_data_region_reference_past_end_then_trap() {
        let mut backing = slots(&[]);
        let mut table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        let mut data = [0u8; 8];
        let reference = Slot::from_u64(reference::data_region_reference(4));
        assert_eq!(
            store(&scope, &mut table, &mut data, reference, Slot::from_i64(5)),
            Err(Trap::DataRegionOutOfBounds(4))
        );
    }

    #[test]
    fn element_when_index_in_bounds_then_reference_to_its_slot() {
        let mut backing = slots(&[24]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        let descriptor = ArrayDescriptor::new(FieldType::I32 as u8, 3, 0);
        let reference = element(&scope, &table, VarIndex::new(0), &descriptor, 2).unwrap();
        assert_eq!(
            reference::data_region_offset(reference.as_u64()),
            Some(24 + 2 * 8)
        );
    }

    #[test]
    fn element_when_index_out_of_bounds_then_trap() {
        let mut backing = slots(&[24]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        let descriptor = ArrayDescriptor::new(FieldType::I32 as u8, 3, 0);
        for index in [-1, 3] {
            assert_eq!(
                element(&scope, &table, VarIndex::new(0), &descriptor, index),
                Err(Trap::ArrayIndexOutOfBounds {
                    var_index: VarIndex::new(0),
                    index: index as i32,
                    total_elements: 3,
                })
            );
        }
    }

    #[test]
    fn referenced_variable_when_variable_reference_then_the_variable() {
        let mut backing = slots(&[1, 24]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        assert_eq!(
            referenced_variable(&scope, &scope, &table, VarIndex::new(0)),
            Ok(VarIndex::new(1))
        );
    }

    #[test]
    fn referenced_variable_when_null_reference_then_trap() {
        let mut backing = vec![Slot::null_ref()];
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        assert_eq!(
            referenced_variable(&scope, &scope, &table, VarIndex::new(0)),
            Err(Trap::NullDereference)
        );
    }

    #[test]
    fn referenced_variable_when_data_region_reference_then_trap() {
        let mut backing = vec![Slot::from_u64(reference::data_region_reference(8))];
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        assert_eq!(
            referenced_variable(&scope, &scope, &table, VarIndex::new(0)),
            Err(Trap::InvalidVariableIndex(VarIndex::new(u16::MAX)))
        );
    }

    #[test]
    fn referenced_variable_when_variable_outside_table_then_trap() {
        let mut backing = slots(&[5]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        assert_eq!(
            referenced_variable(&scope, &scope, &table, VarIndex::new(0)),
            Err(Trap::InvalidVariableIndex(VarIndex::new(5)))
        );
    }

    #[test]
    fn referenced_data_offset_when_data_region_reference_then_its_offset() {
        let mut backing = vec![Slot::from_u64(reference::data_region_reference(40))];
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        assert_eq!(
            referenced_data_offset(&scope, &scope, &table, VarIndex::new(0)),
            Ok(40)
        );
    }

    #[test]
    fn referenced_data_offset_when_variable_reference_then_offset_its_slot_holds() {
        let mut backing = slots(&[1, 24]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        assert_eq!(
            referenced_data_offset(&scope, &scope, &table, VarIndex::new(0)),
            Ok(24)
        );
    }

    #[test]
    fn referenced_data_offset_when_null_reference_then_trap() {
        let mut backing = vec![Slot::null_ref()];
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        assert_eq!(
            referenced_data_offset(&scope, &scope, &table, VarIndex::new(0)),
            Err(Trap::NullDereference)
        );
    }

    #[test]
    fn referenced_element_offset_when_index_in_bounds_then_byte_of_its_slot() {
        let mut backing = slots(&[24]);
        let table = VariableTable::new(&mut backing);
        let descriptor = ArrayDescriptor::new(FieldType::I32 as u8, 3, 0);
        assert_eq!(
            referenced_element_offset(&table, VarIndex::new(0), &descriptor, 2, 48),
            Ok(24 + 2 * 8)
        );
    }

    #[test]
    fn referenced_element_offset_when_index_out_of_bounds_then_trap() {
        let mut backing = slots(&[24]);
        let table = VariableTable::new(&mut backing);
        let descriptor = ArrayDescriptor::new(FieldType::I32 as u8, 3, 0);
        for index in [-1, 3] {
            assert_eq!(
                referenced_element_offset(&table, VarIndex::new(0), &descriptor, index, 48),
                Err(Trap::ArrayIndexOutOfBounds {
                    var_index: VarIndex::new(0),
                    index: index as i32,
                    total_elements: 3,
                })
            );
        }
    }

    #[test]
    fn referenced_element_offset_when_slot_past_data_region_then_trap() {
        let mut backing = slots(&[24]);
        let table = VariableTable::new(&mut backing);
        let descriptor = ArrayDescriptor::new(FieldType::I32 as u8, 3, 0);
        assert_eq!(
            referenced_element_offset(&table, VarIndex::new(0), &descriptor, 2, 47),
            Err(Trap::DataRegionOutOfBounds(40))
        );
    }
}
