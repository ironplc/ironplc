//! Following a reference, and making a reference to an element.
//!
//! A reference names a slot of the variable table or a byte of the data
//! region (`ironplc_container::reference`). Every instruction that follows
//! one does so through [`References`], which checks the access against the
//! variable the reference names (`specs/design/pointer-memory-model.md`,
//! "The check"):
//!
//! - `LOAD_INDIRECT` and `STORE_INDIRECT` read and write the value the
//!   reference names ([`References::load`], [`References::store`]).
//! - `LOAD_ARRAY_DEREF` and `STORE_ARRAY_DEREF` read and write an element
//!   of what it names ([`References::load_element`],
//!   [`References::store_element`]).
//! - `STR_LOAD_ARRAY_DEREF` and `STR_STORE_ARRAY_DEREF` reach a string of
//!   what it names ([`References::string_element`]).
//! - `COPY_REGION_DEREF` copies over a part of what it names
//!   ([`References::region`]).
//!
//! The program file lists each variable a reference can name in its object
//! table (`ironplc_container::ObjectTable`). A reference that names none of
//! them traps, and so does an access that the variable does not hold: one
//! that reaches past the variable, that starts inside a value, or that
//! states a form the value there is not held in. The check takes nothing
//! on the word of the instruction, so it holds whatever the compiler
//! emitted.
//!
//! It takes nothing on the word of the storage either. The slot of an
//! array, a structure or a string holds the offset of the variable's run,
//! and that offset must be where a run the table lists starts. A string's
//! header says how wide its code units are and how many it has room for,
//! so a string is reached only when its header says what the table does,
//! and a copy over a string must bring such a header.
//!
//! `REF_ELEM` makes the data-region reference to an element of an array or
//! a field of a structure, so a `VAR_IN_OUT` parameter refers to the
//! caller's element in place (`specs/design/var-in-out-parameters.md`,
//! "References").

use ironplc_container::{
    reference, ArrayDescriptor, CharWidth, Container, HeldType, ObjectTable, Slot, ValueForm,
    VarIndex, SLOT_BYTES, STRING_HEADER_BYTES,
};

use crate::error::Trap;
use crate::string_ops;
use crate::variable_table::{VariableScope, VariableTable};

/// The object table of a container that has none: it lists no variable, so
/// every reference names none.
static NO_OBJECTS: ObjectTable = ObjectTable {
    held_types: Vec::new(),
    slots: Vec::new(),
    runs: Vec::new(),
};

/// Where one value in an 8-byte slot is.
enum Target {
    /// A slot of the variable table.
    Variable(VarIndex),
    /// The 8-byte slot at this byte of the data region.
    Data(usize),
}

/// Where a variable a reference names is stored.
#[derive(Clone, Copy)]
enum Storage {
    /// In this slot of the variable table: a scalar or a reference.
    Slot(VarIndex),
    /// In the data region, from this byte: a string, an array or a
    /// structure.
    Run(u32),
}

impl Storage {
    /// The byte of the data region the variable starts at, when it is
    /// stored there.
    fn run(self) -> Option<u32> {
        match self {
            Storage::Run(base) => Some(base),
            Storage::Slot(_) => None,
        }
    }
}

/// What a reference names: a variable on the object table, and a byte of
/// it.
struct Named {
    /// The reference's value, for a trap to report.
    reference: u64,
    /// The held type of the variable.
    held_type: u16,
    /// The byte of the variable the reference names.
    offset: u32,
    /// Where the variable is stored.
    storage: Storage,
    /// The slot a variable reference names, for a trap to report.
    variable: Option<VarIndex>,
}

/// A string a reference leads to: where it starts in the data region, and
/// how many code units an access may read or write there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StringElement {
    pub(crate) offset: usize,
    pub(crate) max_length: u16,
}

/// The element an instruction asks for through a reference to an array:
/// the reference, the slot the instruction took it from, the descriptor of
/// the array type the access is made at, and the flat index.
pub(crate) struct Element<'a> {
    pub(crate) reference: Slot,
    pub(crate) ref_var_index: VarIndex,
    pub(crate) descriptor: &'a ArrayDescriptor,
    pub(crate) index: i64,
}

impl Element<'_> {
    /// Checks the index against the descriptor, the bounds of the type the
    /// access is made at. The trap names `variable`, the slot the reference
    /// names, or else the slot the reference was taken from.
    fn check_index(&self, variable: Option<VarIndex>) -> Result<(), Trap> {
        if self.index < 0 || self.index >= i64::from(self.descriptor.total_elements) {
            return Err(Trap::ArrayIndexOutOfBounds {
                var_index: variable.unwrap_or(self.ref_var_index),
                index: self.index as i32,
                total_elements: self.descriptor.total_elements,
            });
        }
        Ok(())
    }
}

/// The check every access through a reference makes: the variables a
/// reference can name, and the scope a variable reference must stay in.
pub(crate) struct References<'a> {
    objects: &'a ObjectTable,
    /// The program instance's scope rather than the frame's: a variable
    /// reference names a variable in a caller's frame, which the callee's
    /// own scope does not cover, while another program instance's partition
    /// stays out of reach.
    entry_scope: &'a VariableScope,
}

impl<'a> References<'a> {
    /// The check against the object table of `container`, for a body that
    /// runs in the program instance whose scope is `entry_scope`.
    pub(crate) fn new(container: &'a Container, entry_scope: &'a VariableScope) -> Self {
        let objects = container
            .type_section
            .as_ref()
            .map_or(&NO_OBJECTS, |types| &types.object_table);
        References {
            objects,
            entry_scope,
        }
    }

    /// What `reference` names. The null reference traps, and so does a
    /// reference that names no variable on the object table: a slot that is
    /// not listed or is outside the program instance's scope, a slot whose
    /// run is not listed, a byte of the data region that no listed run
    /// holds, and a value of neither form.
    fn named(&self, variables: &VariableTable, reference: Slot) -> Result<Named, Trap> {
        if reference.is_null_ref() {
            return Err(Trap::NullDereference);
        }
        let raw = reference.as_u64();
        let invalid = Trap::InvalidReference(raw);
        if let Some(data_offset) = reference::data_region_offset(raw) {
            let run = self.objects.run_object(data_offset).ok_or(invalid)?;
            return Ok(Named {
                reference: raw,
                held_type: run.held_type,
                offset: data_offset - run.data_offset,
                storage: Storage::Run(run.data_offset),
                variable: None,
            });
        }
        let index = reference
            .as_var_index()
            .filter(|index| self.entry_scope.check_access(*index).is_ok())
            .ok_or(invalid.clone())?;
        let slot = self.objects.slot_object(index).ok_or(invalid.clone())?;
        let held = self.held(slot.held_type).ok_or(invalid.clone())?;
        // A scalar or a reference is in the slot. The slot of a string, an
        // array or a structure holds the offset of the variable's run. What
        // a slot holds is not taken on its word: the offset must be where a
        // run the table lists starts, of the same held type.
        let storage = match held.value_form() {
            Some(_) => Storage::Slot(index),
            None => {
                let base = variables.load(index)?.as_i32() as u32;
                self.objects
                    .run_object(base)
                    .filter(|run| run.data_offset == base)
                    .filter(|run| self.held(run.held_type) == Some(held))
                    .map(|run| Storage::Run(run.data_offset))
                    .ok_or(invalid)?
            }
        };
        Ok(Named {
            reference: raw,
            held_type: slot.held_type,
            offset: 0,
            storage,
            variable: Some(index),
        })
    }

    fn held(&self, held_type: u16) -> Option<&HeldType> {
        self.objects.held_types.get(usize::from(held_type))
    }

    /// Where the value at the byte `place` of the variable `named` names is,
    /// when the variable holds one value of the form `form` that starts
    /// there. Any other access does not fit, and traps. The slot is checked
    /// against the data region, whose length is `data_len`.
    fn value(
        &self,
        named: &Named,
        place: Option<u32>,
        form: ValueForm,
        data_len: usize,
    ) -> Result<Target, Trap> {
        let place = place.ok_or(misfit(named, u32::MAX))?;
        self.objects
            .leaf_at(named.held_type, place)
            .filter(|leaf| leaf.start == place && leaf.held.value_form() == Some(form))
            .ok_or(misfit(named, place))?;
        match named.storage {
            Storage::Slot(index) => Ok(Target::Variable(index)),
            Storage::Run(base) => {
                in_data_region(base, place, SLOT_BYTES as usize, data_len).map(Target::Data)
            }
        }
    }

    /// The value of the form `form` that `reference` names
    /// (`LOAD_INDIRECT`).
    pub(crate) fn load(
        &self,
        variables: &VariableTable,
        data_region: &[u8],
        reference: Slot,
        form: ValueForm,
    ) -> Result<Slot, Trap> {
        let named = self.named(variables, reference)?;
        let target = self.value(&named, Some(named.offset), form, data_region.len())?;
        load_target(variables, data_region, target)
    }

    /// Stores `value`, of the form `form`, in what `reference` names
    /// (`STORE_INDIRECT`).
    pub(crate) fn store(
        &self,
        variables: &mut VariableTable,
        data_region: &mut [u8],
        reference: Slot,
        form: ValueForm,
        value: Slot,
    ) -> Result<(), Trap> {
        let named = self.named(variables, reference)?;
        let target = self.value(&named, Some(named.offset), form, data_region.len())?;
        store_target(variables, data_region, target, value)
    }

    /// Where the element `element` asks for is, when it is one value of
    /// the form `form`: the elements are 8-byte slots, one after another
    /// from the byte the reference names. The index is checked against the
    /// descriptor, the bounds of the type the access is made at, and then
    /// the element against the variable itself.
    fn element(
        &self,
        variables: &VariableTable,
        element: &Element,
        form: ValueForm,
        data_len: usize,
    ) -> Result<Target, Trap> {
        let named = self.named(variables, element.reference)?;
        element.check_index(named.variable)?;
        let place = (element.index as u32)
            .checked_mul(SLOT_BYTES)
            .and_then(|bytes| named.offset.checked_add(bytes));
        self.value(&named, place, form, data_len)
    }

    /// The value of the element `element` asks for (`LOAD_ARRAY_DEREF`).
    pub(crate) fn load_element(
        &self,
        variables: &VariableTable,
        data_region: &[u8],
        element: &Element,
        form: ValueForm,
    ) -> Result<Slot, Trap> {
        let target = self.element(variables, element, form, data_region.len())?;
        load_target(variables, data_region, target)
    }

    /// Stores `value` in the element `element` asks for
    /// (`STORE_ARRAY_DEREF`).
    pub(crate) fn store_element(
        &self,
        variables: &mut VariableTable,
        data_region: &mut [u8],
        element: &Element,
        form: ValueForm,
        value: Slot,
    ) -> Result<(), Trap> {
        let target = self.element(variables, element, form, data_region.len())?;
        store_target(variables, data_region, target, value)
    }

    /// The string `element` asks for, as its descriptor lays the strings
    /// out (`STR_LOAD_ARRAY_DEREF`, `STR_STORE_ARRAY_DEREF`). The index is
    /// checked against the descriptor. The variable must hold a string of
    /// the descriptor's encoding that starts at the element's byte, and the
    /// header there must carry that encoding. The access may reach as many
    /// code units as both the descriptor and the variable's own string
    /// allow.
    pub(crate) fn string_element(
        &self,
        variables: &VariableTable,
        data_region: &[u8],
        element: &Element,
    ) -> Result<StringElement, Trap> {
        let named = self.named(variables, element.reference)?;
        element.check_index(None)?;
        let descriptor = element.descriptor;
        let place = (element.index as u32)
            .checked_mul(descriptor.element_stride())
            .and_then(|bytes| named.offset.checked_add(bytes))
            .ok_or(misfit(&named, u32::MAX))?;
        let max_length = self
            .objects
            .leaf_at(named.held_type, place)
            .filter(|leaf| leaf.start == place)
            .and_then(|leaf| match leaf.held {
                HeldType::String {
                    char_width,
                    max_length,
                } if *char_width == descriptor.element_char_width() => Some(*max_length),
                _ => None,
            })
            .ok_or(misfit(&named, place))?;
        // A variable that holds a string is stored in the data region.
        let base = named.storage.run().ok_or(misfit(&named, place))?;
        let offset = base as usize + place as usize;
        // The string's own header says how wide a code unit is, and the
        // copy goes by it, so it must say what the table does.
        let header = string_header(data_region, offset)?;
        if header.char_width != Some(descriptor.element_char_width()) {
            return Err(misfit(&named, place));
        }
        Ok(StringElement {
            offset,
            max_length: max_length.min(descriptor.element_extra),
        })
    }

    /// The byte of the data region where the `count` bytes
    /// `COPY_REGION_DEREF` writes start: the byte `reference` names. The
    /// bytes must be whole values of the variable, so the copy stays inside
    /// it and cuts no value of it.
    ///
    /// The copy writes the header of each string it covers, and every later
    /// store to that string goes by the header. So the bytes it copies there,
    /// from `source` on, must be the header of a string of the encoding and
    /// the capacity the table records.
    pub(crate) fn region(
        &self,
        variables: &VariableTable,
        data_region: &[u8],
        reference: Slot,
        source: usize,
        count: usize,
    ) -> Result<usize, Trap> {
        let named = self.named(variables, reference)?;
        let outside = misfit(&named, named.offset);
        let length = u32::try_from(count)
            .ok()
            .filter(|count| {
                self.objects
                    .holds_whole(named.held_type, named.offset, *count)
            })
            .ok_or(outside.clone())?;
        let base = named.storage.run().ok_or(outside)?;
        for string in self
            .objects
            .strings_in(named.held_type, named.offset, length)
        {
            let copied = source.saturating_add((string.start - named.offset) as usize);
            let header = string_header(data_region, copied)?;
            if !header.is_of(string.held) {
                return Err(misfit(&named, string.start));
            }
        }
        Ok(base as usize + named.offset as usize)
    }
}

/// The header of a string in the data region.
struct StringHeader {
    max_length: u16,
    length: u16,
    /// `None` for a header that states no encoding.
    char_width: Option<CharWidth>,
}

impl StringHeader {
    /// Whether this is the header of a value of the held type `held`: a
    /// string of the same encoding and capacity, no longer than its
    /// capacity.
    fn is_of(&self, held: &HeldType) -> bool {
        matches!(
            held,
            HeldType::String { char_width, max_length }
                if self.char_width == Some(*char_width)
                    && self.max_length == *max_length
                    && self.length <= *max_length
        )
    }
}

/// The string header at the byte `offset` of the data region, which must
/// lie inside it.
fn string_header(data_region: &[u8], offset: usize) -> Result<StringHeader, Trap> {
    let outside = Trap::DataRegionOutOfBounds(offset as u32);
    if offset
        .checked_add(STRING_HEADER_BYTES)
        .is_none_or(|end| end > data_region.len())
    {
        return Err(outside);
    }
    Ok(StringHeader {
        max_length: string_ops::str_read_max_len(data_region, offset),
        length: string_ops::str_read_cur_len(data_region, offset),
        char_width: string_ops::str_read_char_width(data_region, offset).ok(),
    })
}

/// The trap of an access at the byte `offset` of the variable `named`
/// names that does not fit it.
fn misfit(named: &Named, offset: u32) -> Trap {
    Trap::AccessDoesNotFit {
        reference: named.reference,
        offset,
    }
}

/// The byte of the data region where the `bytes` bytes at the byte `place`
/// of the run that starts at `base` start. A run on the object table lies
/// inside the data region, which the VM checks when it loads the container.
/// The start of any other run comes from a slot, so the bytes are checked
/// against the data region, whose length is `data_len`.
fn in_data_region(base: u32, place: u32, bytes: usize, data_len: usize) -> Result<usize, Trap> {
    let start = base as usize + place as usize;
    match start.checked_add(bytes) {
        Some(end) if end <= data_len => Ok(start),
        _ => Err(Trap::DataRegionOutOfBounds(start as u32)),
    }
}

/// The value in the slot `target`.
fn load_target(
    variables: &VariableTable,
    data_region: &[u8],
    target: Target,
) -> Result<Slot, Trap> {
    match target {
        Target::Variable(index) => variables.load(index),
        Target::Data(offset) => {
            let mut buf = [0u8; SLOT_BYTES as usize];
            buf.copy_from_slice(&data_region[offset..offset + SLOT_BYTES as usize]);
            Ok(Slot::from_i64(i64::from_le_bytes(buf)))
        }
    }
}

/// Stores `value` in the slot `target`.
fn store_target(
    variables: &mut VariableTable,
    data_region: &mut [u8],
    target: Target,
    value: Slot,
) -> Result<(), Trap> {
    match target {
        Target::Variable(index) => variables.store(index, value),
        Target::Data(offset) => {
            data_region[offset..offset + SLOT_BYTES as usize]
                .copy_from_slice(&value.as_i64().to_le_bytes());
            Ok(())
        }
    }
}

/// The reference the slot of `ref_var_index` holds, which `scope`, the
/// current frame's, must cover.
pub(crate) fn held_reference(
    scope: &VariableScope,
    variables: &VariableTable,
    ref_var_index: VarIndex,
) -> Result<Slot, Trap> {
    scope.check_access(ref_var_index)?;
    variables.load(ref_var_index)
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
    use ironplc_container::{FieldType, RunObject, ScalarForm, SlotObject};

    fn slots(values: &[i64]) -> Vec<Slot> {
        values.iter().map(|value| Slot::from_i64(*value)).collect()
    }

    /// A table that lists slot 0, a 32-bit value, slot 1, an array of two
    /// 32-bit values whose offset the slot holds, slot 2, of a held type
    /// the table does not have, the array's run at byte 8, and the run of
    /// an array of one such value at byte 24.
    fn objects() -> ObjectTable {
        ObjectTable {
            held_types: vec![
                HeldType::Scalar(ScalarForm::B32),
                HeldType::Array {
                    element: 0,
                    count: 2,
                    stride: 8,
                },
                HeldType::Array {
                    element: 0,
                    count: 1,
                    stride: 8,
                },
            ],
            slots: vec![
                SlotObject {
                    var_index: VarIndex::new(0),
                    held_type: 0,
                },
                SlotObject {
                    var_index: VarIndex::new(1),
                    held_type: 1,
                },
                SlotObject {
                    var_index: VarIndex::new(2),
                    held_type: 9,
                },
            ],
            runs: vec![
                RunObject {
                    data_offset: 8,
                    held_type: 1,
                },
                RunObject {
                    data_offset: 24,
                    held_type: 2,
                },
            ],
        }
    }

    const B32: ValueForm = ValueForm::Scalar(ScalarForm::B32);

    #[test]
    fn load_when_variable_in_slot_then_slot_value() {
        let table = objects();
        let mut backing = slots(&[42, 0, 0]);
        let variables = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(variables.len());
        let references = References {
            objects: &table,
            entry_scope: &scope,
        };

        let loaded = references.load(&variables, &[0u8; 16], Slot::from_i64(0), B32);

        assert_eq!(loaded.unwrap().as_i64(), 42);
    }

    #[test]
    fn load_when_slot_holds_offset_of_array_then_first_element() {
        let table = objects();
        let mut backing = slots(&[0, 8, 0]);
        let variables = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(variables.len());
        let references = References {
            objects: &table,
            entry_scope: &scope,
        };
        let mut data = [0u8; 24];
        data[8..16].copy_from_slice(&(-7i64).to_le_bytes());

        let loaded = references.load(&variables, &data, Slot::from_i64(1), B32);

        assert_eq!(loaded.unwrap().as_i64(), -7);
    }

    /// What a slot holds is not taken on its word: the offset must be
    /// where the table lists a run of the slot's held type.
    #[rstest::rstest]
    #[case::before_every_run(0)]
    #[case::inside_its_run(16)]
    #[case::run_of_another_held_type(24)]
    #[case::after_every_run(32)]
    #[case::past_the_data_region(4096)]
    #[case::negative(-8)]
    fn load_when_slot_holds_offset_of_no_run_of_its_held_type_then_invalid_reference(
        #[case] held: i64,
    ) {
        let table = objects();
        let mut backing = slots(&[0, held, 0]);
        let variables = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(variables.len());
        let references = References {
            objects: &table,
            entry_scope: &scope,
        };

        let loaded = references.load(&variables, &[0u8; 32], Slot::from_i64(1), B32);

        assert_eq!(loaded, Err(Trap::InvalidReference(1)));
    }

    /// A run the table lists lies inside the data region of a container
    /// the VM loaded. One that does not is a fault of the container.
    #[test]
    fn load_when_listed_run_past_data_region_then_out_of_bounds() {
        let table = objects();
        let mut backing = slots(&[0, 8, 0]);
        let variables = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(variables.len());
        let references = References {
            objects: &table,
            entry_scope: &scope,
        };

        let loaded = references.load(&variables, &[0u8; 8], Slot::from_i64(1), B32);

        assert_eq!(loaded, Err(Trap::DataRegionOutOfBounds(8)));
    }

    #[test]
    fn load_when_slot_object_has_no_held_type_then_invalid_reference() {
        let table = objects();
        let mut backing = slots(&[0, 0, 0]);
        let variables = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(variables.len());
        let references = References {
            objects: &table,
            entry_scope: &scope,
        };

        let loaded = references.load(&variables, &[0u8; 16], Slot::from_i64(2), B32);

        assert_eq!(loaded, Err(Trap::InvalidReference(2)));
    }

    /// An element so far from the byte the reference names that its place
    /// does not fit in 32 bits is not an element of the variable.
    #[test]
    fn load_element_when_place_overflows_then_access_does_not_fit() {
        let table = objects();
        let mut backing = slots(&[0, 8, 0]);
        let variables = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(variables.len());
        let references = References {
            objects: &table,
            entry_scope: &scope,
        };
        let descriptor = ArrayDescriptor::new(FieldType::I32 as u8, u32::MAX, 0);

        let loaded = references.load_element(
            &variables,
            &[0u8; 16],
            &Element {
                reference: Slot::from_i64(1),
                ref_var_index: VarIndex::new(1),
                descriptor: &descriptor,
                index: 1 << 29,
            },
            B32,
        );

        assert_eq!(
            loaded,
            Err(Trap::AccessDoesNotFit {
                reference: 1,
                offset: u32::MAX,
            })
        );
    }

    #[test]
    fn held_reference_when_variable_in_scope_then_its_value() {
        let mut backing = slots(&[0, 5]);
        let variables = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(variables.len());

        let held = held_reference(&scope, &variables, VarIndex::new(1));

        assert_eq!(held.unwrap().as_i64(), 5);
    }

    #[test]
    fn held_reference_when_variable_outside_scope_then_invalid_variable_index() {
        let mut backing = slots(&[0, 5]);
        let variables = VariableTable::new(&mut backing);
        let scope = VariableScope {
            shared_globals_size: 0,
            instance_offset: 0,
            instance_count: 1,
        };

        let held = held_reference(&scope, &variables, VarIndex::new(1));

        assert_eq!(held, Err(Trap::InvalidVariableIndex(VarIndex::new(1))));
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
    fn element_when_offset_overflows_then_out_of_bounds() {
        let mut backing = slots(&[-8]);
        let table = VariableTable::new(&mut backing);
        let scope = VariableScope::permissive(table.len());
        let descriptor = ArrayDescriptor::new(FieldType::I32 as u8, 3, 0);

        let reference = element(&scope, &table, VarIndex::new(0), &descriptor, 2);

        assert_eq!(reference, Err(Trap::DataRegionOutOfBounds(-8i32 as u32)));
    }
}
