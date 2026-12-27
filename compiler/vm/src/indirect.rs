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
//! `REF_ELEM` makes the data-region reference to an element of an array or
//! a field of a structure, so a `VAR_IN_OUT` parameter refers to the
//! caller's element in place (`specs/design/var-in-out-parameters.md`,
//! "References").

use ironplc_container::{
    reference, ArrayDescriptor, Container, HeldType, ObjectTable, Slot, ValueForm, VarIndex,
    SLOT_BYTES,
};

use crate::error::Trap;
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
    /// not listed or is outside the program instance's scope, a byte of the
    /// data region that no listed run holds, and a value of neither form.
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
        let held = self.held(slot.held_type).ok_or(invalid)?;
        // A scalar or a reference is in the slot. The slot of a string, an
        // array or a structure holds the offset of the variable's run.
        let storage = match held.value_form() {
            Some(_) => Storage::Slot(index),
            None => Storage::Run(variables.load(index)?.as_i32() as u32),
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

    /// Where element `index` of what `reference` names is, when that
    /// element is one value of the form `form`: the elements are 8-byte
    /// slots, one after another from the byte the reference names. The
    /// index is checked against `descriptor`, the bounds of the type the
    /// access is made at, and then the element against the variable itself.
    fn element(
        &self,
        variables: &VariableTable,
        reference: Slot,
        ref_var_index: VarIndex,
        descriptor: &ArrayDescriptor,
        index: i64,
        form: ValueForm,
        data_len: usize,
    ) -> Result<Target, Trap> {
        let named = self.named(variables, reference)?;
        if index < 0 || index >= i64::from(descriptor.total_elements) {
            return Err(Trap::ArrayIndexOutOfBounds {
                var_index: named.variable.unwrap_or(ref_var_index),
                index: index as i32,
                total_elements: descriptor.total_elements,
            });
        }
        let place = (index as u32)
            .checked_mul(SLOT_BYTES)
            .and_then(|bytes| named.offset.checked_add(bytes));
        self.value(&named, place, form, data_len)
    }

    /// Element `index` of what `reference` names (`LOAD_ARRAY_DEREF`).
    /// `ref_var_index` is the slot the instruction took the reference from.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn load_element(
        &self,
        variables: &VariableTable,
        data_region: &[u8],
        reference: Slot,
        ref_var_index: VarIndex,
        descriptor: &ArrayDescriptor,
        index: i64,
        form: ValueForm,
    ) -> Result<Slot, Trap> {
        let target = self.element(
            variables,
            reference,
            ref_var_index,
            descriptor,
            index,
            form,
            data_region.len(),
        )?;
        load_target(variables, data_region, target)
    }

    /// Stores `value` in element `index` of what `reference` names
    /// (`STORE_ARRAY_DEREF`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn store_element(
        &self,
        variables: &mut VariableTable,
        data_region: &mut [u8],
        reference: Slot,
        ref_var_index: VarIndex,
        descriptor: &ArrayDescriptor,
        index: i64,
        form: ValueForm,
        value: Slot,
    ) -> Result<(), Trap> {
        let target = self.element(
            variables,
            reference,
            ref_var_index,
            descriptor,
            index,
            form,
            data_region.len(),
        )?;
        store_target(variables, data_region, target, value)
    }

    /// The string that is element `index` of what `reference` names, as
    /// `descriptor` lays the strings out (`STR_LOAD_ARRAY_DEREF`,
    /// `STR_STORE_ARRAY_DEREF`). The index is checked against the
    /// descriptor. The variable must hold a string of the descriptor's
    /// encoding that starts at the element's byte. The access may reach as
    /// many code units as both the descriptor and the variable's own string
    /// allow.
    pub(crate) fn string_element(
        &self,
        variables: &VariableTable,
        reference: Slot,
        ref_var_index: VarIndex,
        descriptor: &ArrayDescriptor,
        index: i64,
    ) -> Result<StringElement, Trap> {
        let named = self.named(variables, reference)?;
        if index < 0 || index >= i64::from(descriptor.total_elements) {
            return Err(Trap::ArrayIndexOutOfBounds {
                var_index: ref_var_index,
                index: index as i32,
                total_elements: descriptor.total_elements,
            });
        }
        let place = (index as u32)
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
        let Storage::Run(base) = named.storage else {
            return Err(misfit(&named, place));
        };
        Ok(StringElement {
            offset: base as usize + place as usize,
            max_length: max_length.min(descriptor.element_extra),
        })
    }

    /// The byte of the data region where the `count` bytes
    /// `COPY_REGION_DEREF` writes start: the byte `reference` names. The
    /// bytes must be whole values of the variable, so the copy stays inside
    /// it and cuts no value of it.
    pub(crate) fn region(
        &self,
        variables: &VariableTable,
        reference: Slot,
        count: usize,
    ) -> Result<usize, Trap> {
        let named = self.named(variables, reference)?;
        let whole = u32::try_from(count).is_ok_and(|count| {
            self.objects
                .holds_whole(named.held_type, named.offset, count)
        });
        match named.storage {
            Storage::Run(base) if whole => Ok(base as usize + named.offset as usize),
            Storage::Run(_) | Storage::Slot(_) => Err(misfit(&named, named.offset)),
        }
    }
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
