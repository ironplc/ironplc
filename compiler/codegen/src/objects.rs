//! The object table codegen writes: each variable a reference can name.
//!
//! The VM checks every access through a reference against the variable the
//! reference names (`specs/design/pointer-memory-model.md`, "The check"),
//! and the object table is its record of those variables. A variable is
//! listed where codegen makes a reference to it, so the table holds the
//! variables whose address the program takes and those codegen refers to by
//! a reference of its own, and no others.
//!
//! A variable in a slot of its own is listed as a slot. So is a string, an
//! array or a structure that a reference names by the slot that holds its
//! offset. A run of the data region is listed when a reference names a
//! byte of it: the header of a string variable, and an element or a field
//! of an array or a structure.
//!
//! How a value is held follows the layout (`layout/region.rs`): one 8-byte
//! slot for a scalar or a reference, a string at its own size, an array's
//! elements one after another, and a structure's fields each from the slot
//! it starts at.

use std::collections::{BTreeMap, HashMap};

use ironplc_container::{
    string_region_size, HeldField, HeldType, ObjectTable, RunObject, ScalarForm, SlotObject,
    ValueForm, VarIndex, SLOT_BYTES,
};
use ironplc_ir::lowered::{TypeId, TypeKind, TypeTable};

use crate::body::slot_type;
use crate::compile::{Signedness, VarTypeInfo};
use crate::layout::{field_slots, slots, string_shape, ArrayShape};

/// How a value of the type `ty` is held when it is one value in a slot: a
/// scalar of the form its slot type gives, or a reference. `None` for a
/// string, an array, a structure, a function block and a program.
pub(crate) fn value_form(types: &TypeTable, ty: TypeId) -> Option<ValueForm> {
    match types.kind(ty)? {
        TypeKind::Reference { .. } => Some(ValueForm::Reference),
        TypeKind::Bool
        | TypeKind::Integer { .. }
        | TypeKind::BitString { .. }
        | TypeKind::Real { .. }
        | TypeKind::Temporal { .. }
        | TypeKind::Enumeration { .. }
        | TypeKind::Subrange { .. } => scalar_form(slot_type(types, ty)?).map(ValueForm::Scalar),
        TypeKind::String(_)
        | TypeKind::Array { .. }
        | TypeKind::Structure { .. }
        | TypeKind::FunctionBlock { .. }
        | TypeKind::Program { .. } => None,
    }
}

/// The form a scalar a slot holds as `held` has: a value narrower than 32
/// bits is extended by its own sign, so its sign is part of its form, and a
/// wider one is held one way.
pub(crate) fn scalar_form(held: VarTypeInfo) -> Option<ScalarForm> {
    match (held.storage_bits, held.signedness) {
        (1, _) => Some(ScalarForm::Bool),
        (8, Signedness::Signed) => Some(ScalarForm::S8),
        (8, Signedness::Unsigned) => Some(ScalarForm::U8),
        (16, Signedness::Signed) => Some(ScalarForm::S16),
        (16, Signedness::Unsigned) => Some(ScalarForm::U16),
        (32, _) => Some(ScalarForm::B32),
        (64, _) => Some(ScalarForm::B64),
        _ => None,
    }
}

/// The variables a reference can name, as codegen lists them while it
/// compiles the bodies that make the references.
#[derive(Debug, Default)]
pub(crate) struct Objects {
    held_types: Vec<HeldType>,
    /// The index of each held type, so that a type is listed once.
    indexes: HashMap<HeldType, u16>,
    /// The held type of each slot listed, by the slot's index.
    slots: BTreeMap<u16, u16>,
    /// The held type of each run listed, by the byte it starts at.
    runs: BTreeMap<u32, u16>,
}

impl Objects {
    /// Lists the slot `var_index`, whose variable is of the type `ty`.
    /// `None` when the table has no way to say how a value of that type is
    /// held, or no room for it.
    pub(crate) fn list_slot(
        &mut self,
        types: &TypeTable,
        var_index: VarIndex,
        ty: TypeId,
    ) -> Option<()> {
        let held_type = self.held_type(types, ty)?;
        self.slots.insert(var_index.raw(), held_type);
        Some(())
    }

    /// Lists the run of the data region that starts at the byte
    /// `data_offset` and holds a value of the type `ty`. `None` as for
    /// [`Self::list_slot`].
    pub(crate) fn list_run(
        &mut self,
        types: &TypeTable,
        data_offset: u32,
        ty: TypeId,
    ) -> Option<()> {
        let held_type = self.held_type(types, ty)?;
        // Of two runs that start at one byte, the longer describes both.
        let longer = self
            .runs
            .get(&data_offset)
            .is_none_or(|listed| self.size_of(*listed) <= self.size_of(held_type));
        if longer {
            self.runs.insert(data_offset, held_type);
        }
        Some(())
    }

    /// The bytes a value of the held type `held_type` takes.
    fn size_of(&self, held_type: u16) -> u32 {
        match self.held_types.get(usize::from(held_type)) {
            Some(HeldType::Scalar(_) | HeldType::Reference) => SLOT_BYTES,
            Some(HeldType::String {
                char_width,
                max_length,
            }) => string_region_size(*max_length, *char_width),
            Some(HeldType::Array { count, stride, .. }) => count.saturating_mul(*stride),
            Some(HeldType::Structure { size, .. }) => *size,
            None => 0,
        }
    }

    /// The index of the held type of a value of the type `ty`, which is
    /// added with those it names when the table does not have it yet.
    fn held_type(&mut self, types: &TypeTable, ty: TypeId) -> Option<u16> {
        let held = match types.kind(ty)? {
            TypeKind::String(shape) => {
                let (max_length, char_width) = string_shape(*shape)?;
                HeldType::String {
                    char_width,
                    max_length,
                }
            }
            TypeKind::Array { .. } => {
                let shape = ArrayShape::of(types, ty)?;
                let element = self.held_type(types, shape.element)?;
                // A string element takes its own size, and any other a
                // whole number of slots (`layout/region.rs`).
                let stride = match types.kind(shape.element)? {
                    TypeKind::String(string) => {
                        let (max_length, char_width) = string_shape(*string)?;
                        string_region_size(max_length, char_width)
                    }
                    _ => slots(types, shape.element)?.checked_mul(SLOT_BYTES)?,
                };
                HeldType::Array {
                    element,
                    count: shape.elements()?,
                    stride,
                }
            }
            TypeKind::Structure { .. } => {
                let fields = field_slots(types, ty)?
                    .into_iter()
                    .map(|(slot, field)| {
                        Some(HeldField {
                            offset: slot.checked_mul(SLOT_BYTES)?,
                            held_type: self.held_type(types, field.ty)?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                HeldType::Structure {
                    size: slots(types, ty)?.checked_mul(SLOT_BYTES)?,
                    fields,
                }
            }
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::Reference { .. } => match value_form(types, ty)? {
                ValueForm::Scalar(form) => HeldType::Scalar(form),
                ValueForm::Reference => HeldType::Reference,
            },
            TypeKind::FunctionBlock { .. } | TypeKind::Program { .. } => return None,
        };
        if let Some(index) = self.indexes.get(&held) {
            return Some(*index);
        }
        let index = u16::try_from(self.held_types.len()).ok()?;
        self.held_types.push(held.clone());
        self.indexes.insert(held, index);
        Some(index)
    }

    /// The table of the variables listed: the slots in the order of their
    /// indexes, and the runs in the order they lie. A run that lies inside
    /// another is described by the one that holds it, and is left out, so
    /// that no two runs of the table overlap.
    pub(crate) fn into_table(self) -> ObjectTable {
        let slots = self
            .slots
            .iter()
            .map(|(var_index, held_type)| SlotObject {
                var_index: VarIndex::new(*var_index),
                held_type: *held_type,
            })
            .collect();
        let mut runs: Vec<RunObject> = Vec::with_capacity(self.runs.len());
        let mut end = 0u32;
        for (&data_offset, &held_type) in &self.runs {
            let run_end = data_offset.saturating_add(self.size_of(held_type));
            if !runs.is_empty() && run_end <= end {
                continue;
            }
            end = run_end;
            runs.push(RunObject {
                data_offset,
                held_type,
            });
        }
        ObjectTable {
            held_types: self.held_types,
            slots,
            runs,
        }
    }
}
