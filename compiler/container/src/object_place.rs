//! Finding what a reference names in an [`ObjectTable`].
//!
//! The VM checks every access through a reference against the variable the
//! reference names (`specs/design/pointer-memory-model.md`, "The check").
//! These are the lookups that check makes: the object a slot or a byte of
//! the data region belongs to, and the value held at a byte of a variable.
//!
//! Each lookup answers `None` when the table has no answer, so none of them
//! relies on the table having been validated.

use crate::object_table::{HeldType, ObjectTable, RunObject, ScalarForm, SlotObject};
use crate::string_layout::string_region_size;
use crate::type_section::SLOT_BYTES;
use crate::{ContainerError, VarIndex};

/// How the value an access through a reference reads or writes is held: as
/// a scalar of one form, or as a reference.
///
/// `LOAD_INDIRECT`, `STORE_INDIRECT`, `LOAD_ARRAY_DEREF` and
/// `STORE_ARRAY_DEREF` each state one in an operand byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueForm {
    /// A scalar of this form.
    Scalar(ScalarForm),
    /// A reference.
    Reference,
}

/// The byte that states [`ValueForm::Reference`]. A lower byte states the
/// scalar form of the same value.
const FORM_REFERENCE: u8 = 7;

impl ValueForm {
    /// The byte an instruction states this form with.
    pub const fn as_u8(self) -> u8 {
        match self {
            ValueForm::Scalar(form) => form as u8,
            ValueForm::Reference => FORM_REFERENCE,
        }
    }

    /// The form the byte `v` states; an error for a byte that states none.
    pub fn from_u8(v: u8) -> Result<Self, ContainerError> {
        match v {
            FORM_REFERENCE => Ok(ValueForm::Reference),
            _ => ScalarForm::from_u8(v).map(ValueForm::Scalar),
        }
    }
}

impl HeldType {
    /// The form of the value this held type is, when it is one value in an
    /// 8-byte slot: a scalar or a reference. `None` for a string, an array
    /// and a structure.
    pub fn value_form(&self) -> Option<ValueForm> {
        match self {
            HeldType::Scalar(form) => Some(ValueForm::Scalar(*form)),
            HeldType::Reference => Some(ValueForm::Reference),
            HeldType::String { .. } | HeldType::Array { .. } | HeldType::Structure { .. } => None,
        }
    }
}

/// A value that is no array and no structure, found at a byte of a
/// variable: a scalar, a reference or a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leaf<'a> {
    /// How the value is held.
    pub held: &'a HeldType,
    /// The byte of the variable the value starts at.
    pub start: u32,
}

/// The strings that start in a run of bytes of a value, one after another
/// ([`ObjectTable::strings_in`]).
pub struct Strings<'a> {
    table: &'a ObjectTable,
    held_type: u16,
    byte: u32,
    end: u32,
}

impl<'a> Iterator for Strings<'a> {
    type Item = Leaf<'a>;

    fn next(&mut self) -> Option<Leaf<'a>> {
        while self.byte < self.end {
            let at = self.byte;
            let (leaf, next) = self.table.leaf_and_next(self.held_type, at);
            // Onward at each step, whatever the table says.
            self.byte = next.max(at.saturating_add(1));
            match leaf {
                Some(leaf) if leaf.start == at && matches!(leaf.held, HeldType::String { .. }) => {
                    return Some(leaf);
                }
                _ => {}
            }
        }
        None
    }
}

impl ObjectTable {
    /// The object of the slot `var_index`, when a reference can name the
    /// slot.
    pub fn slot_object(&self, var_index: VarIndex) -> Option<&SlotObject> {
        self.slots
            .binary_search_by_key(&var_index.raw(), |slot| slot.var_index.raw())
            .ok()
            .and_then(|index| self.slots.get(index))
    }

    /// The run that holds the byte `data_offset` of the data region, when a
    /// reference can name one that does.
    pub fn run_object(&self, data_offset: u32) -> Option<&RunObject> {
        let after = self
            .runs
            .partition_point(|run| run.data_offset <= data_offset);
        let run = self.runs.get(after.checked_sub(1)?)?;
        let size = self.size_of(run.held_type)?;
        (data_offset - run.data_offset < size).then_some(run)
    }

    /// The bytes a value of the held type `held_type` takes.
    pub fn size_of(&self, held_type: u16) -> Option<u32> {
        match self.held_types.get(usize::from(held_type))? {
            HeldType::Scalar(_) | HeldType::Reference => Some(SLOT_BYTES),
            HeldType::String {
                char_width,
                max_length,
            } => Some(string_region_size(*max_length, *char_width)),
            HeldType::Array { count, stride, .. } => count.checked_mul(*stride),
            HeldType::Structure { size, .. } => Some(*size),
        }
    }

    /// The scalar, reference or string that holds the byte `offset` of a
    /// value of the held type `held_type`: the element of an array and the
    /// field of a structure are looked into, to any depth. `None` when the
    /// byte is outside the value, or in no element or field of it.
    pub fn leaf_at(&self, held_type: u16, offset: u32) -> Option<Leaf<'_>> {
        let mut held_type = held_type;
        let mut start = 0u32;
        loop {
            let within = offset - start;
            let inner = match self.held_types.get(usize::from(held_type))? {
                held @ (HeldType::Scalar(_) | HeldType::Reference | HeldType::String { .. }) => {
                    return (within < self.size_of(held_type)?).then_some(Leaf { held, start });
                }
                HeldType::Array {
                    element,
                    count,
                    stride,
                } => {
                    let index = within.checked_div(*stride)?;
                    if index >= *count {
                        return None;
                    }
                    start += index * stride;
                    *element
                }
                HeldType::Structure { fields, .. } => {
                    let after = fields.partition_point(|field| field.offset <= within);
                    let field = fields.get(after.checked_sub(1)?)?;
                    start += field.offset;
                    field.held_type
                }
            };
            // A held type names only types before it, so the walk ends.
            if inner >= held_type {
                return None;
            }
            held_type = inner;
        }
    }

    /// Each string that starts in the `count` bytes from the byte `offset`
    /// of a value of the held type `held_type`, in the order they lie.
    pub fn strings_in(&self, held_type: u16, offset: u32, count: u32) -> Strings<'_> {
        // No string starts past the end of the value.
        let size = self.size_of(held_type).unwrap_or(0);
        Strings {
            table: self,
            held_type,
            byte: offset,
            end: offset.saturating_add(count).min(size),
        }
    }

    /// The scalar, reference or string that holds the byte `offset` of a
    /// value of the held type `held_type`, as [`Self::leaf_at`] finds it,
    /// and the byte to look at next for a string: the byte after that
    /// value, or after the gap or the values with no string that the byte
    /// is in.
    fn leaf_and_next(&self, held_type: u16, offset: u32) -> (Option<Leaf<'_>>, u32) {
        let mut held_type = held_type;
        let mut start = 0u32;
        // The byte after the part of the value the walk has come down to.
        let mut limit = self.size_of(held_type).unwrap_or(0);
        loop {
            let Some(held) = self.held_types.get(usize::from(held_type)) else {
                return (None, limit);
            };
            let within = offset.saturating_sub(start);
            let inner = match held {
                HeldType::Scalar(_) | HeldType::Reference | HeldType::String { .. } => {
                    let size = self.size_of(held_type).unwrap_or(0);
                    return if within < size {
                        (Some(Leaf { held, start }), start.saturating_add(size))
                    } else {
                        (None, limit)
                    };
                }
                HeldType::Array {
                    element,
                    count,
                    stride,
                } => {
                    let Some(index) = within.checked_div(*stride).filter(|index| index < count)
                    else {
                        return (None, limit);
                    };
                    if self.holds_no_string(*element) {
                        let end = start.saturating_add(count.saturating_mul(*stride));
                        return (None, end);
                    }
                    start = start.saturating_add(index.saturating_mul(*stride));
                    limit = start.saturating_add(*stride);
                    *element
                }
                HeldType::Structure { fields, .. } => {
                    let after = fields.partition_point(|field| field.offset <= within);
                    // After the last field, no string starts before the
                    // end of the part the walk came down to.
                    let next = fields
                        .get(after)
                        .map_or(limit, |field| field.offset.saturating_add(start));
                    let Some(field) = after.checked_sub(1).and_then(|index| fields.get(index))
                    else {
                        return (None, next);
                    };
                    limit = next;
                    start = start.saturating_add(field.offset);
                    field.held_type
                }
            };
            // A held type names only types before it, so the walk ends.
            if inner >= held_type {
                return (None, limit);
            }
            held_type = inner;
        }
    }

    /// Whether a value of the held type `held_type` is seen to hold no
    /// string by looking no further than its own fields: a scalar, a
    /// reference, or a structure of those. Any other value may hold one.
    fn holds_no_string(&self, held_type: u16) -> bool {
        let in_a_slot = |held_type: u16| {
            matches!(
                self.held_types.get(usize::from(held_type)),
                Some(HeldType::Scalar(_) | HeldType::Reference)
            )
        };
        match self.held_types.get(usize::from(held_type)) {
            Some(HeldType::Scalar(_) | HeldType::Reference) => true,
            Some(HeldType::Structure { fields, .. }) => {
                fields.iter().all(|field| in_a_slot(field.held_type))
            }
            Some(HeldType::String { .. } | HeldType::Array { .. }) | None => false,
        }
    }

    /// Whether the `count` bytes from the byte `offset` of a value of the
    /// held type `held_type` are whole values of it: they lie inside the
    /// value, start where a scalar, a reference or a string does, and end
    /// where one does or between two, so that none is cut.
    pub fn holds_whole(&self, held_type: u16, offset: u32, count: u32) -> bool {
        let Some(size) = self.size_of(held_type) else {
            return false;
        };
        let Some(end) = offset.checked_add(count).filter(|end| *end <= size) else {
            return false;
        };
        let starts_value =
            |byte: u32| matches!(self.leaf_at(held_type, byte), Some(leaf) if leaf.start == byte);
        // The bytes after the last element of an array of strings, up to
        // the next field, are in no value, and bytes that end there cut
        // none.
        let cuts_none = |byte: u32| {
            self.leaf_at(held_type, byte)
                .is_none_or(|leaf| leaf.start == byte)
        };
        starts_value(offset) && (end == size || cuts_none(end))
    }
}
