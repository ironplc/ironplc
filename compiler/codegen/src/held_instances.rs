//! The storage of the instances, strings, structures and arrays that the
//! fields of a function block hold.
//!
//! An instance's slot holds the data region offset of its fields, one slot
//! each. A field of a function block type holds an
//! instance too, `ob` in `VAR_OUTPUT ob : F; END_VAR`. The layout reserves
//! the fields of that instance after those of the instance that holds it,
//! and the setup block stores their offset in the field's slot, so the
//! field's slot holds what an instance's slot holds. An instance that a field
//! of a held instance holds is laid out the same way, to any depth: the
//! analyzer rejects a block that holds itself (P4005). How large an
//! instance's run is, and where in it each field and what it holds is, is
//! the layout's to say (`layout/instance_run.rs`): this module records the
//! offsets it gives and emits the stores of them.
//!
//! A structure or array field, `p` in `VAR p : ARRAY[0..2] OF DINT;
//! END_VAR`, has a run of the data region of its own the same way
//! (ADR-0068, REQ-LOW-codegen-219): the layout reserves it after the fields
//! of the instance that holds it, and the setup block stores its offset in
//! the field's slot, so the field's slot holds what the slot of a structure
//! or an array variable holds. A call copies the slot into the block's body
//! and back, so the body reaches the structure or array through its copy
//! slot as it reaches its own variable's.
//!
//! A string field, `t` in `VAR_OUTPUT t : STRING; END_VAR`, has a run of
//! its own the same way (ADR-0068, REQ-LOW-codegen-235), whose header the
//! setup block writes. The block's body and its methods reach the string at
//! the offset the field's copy slot holds ([`StringField`]); a caller at the
//! offset the field's slot holds, which it first takes in the scope's region
//! scratch slot, since the string instructions name the slot they read the
//! offset from.
//!
//! The block's body and its methods reach a held instance through the
//! field's copy slot, which the call copies the field into: a call of it,
//! and a read or write of one of its fields, push the slot's offset as they
//! push the slot of an instance the layout keeps storage for
//! ([`reached`]).

use std::collections::HashMap;

use ironplc_container::{CharWidth, FbTypeId, VarIndex};
use ironplc_ir::lowered::{FieldIdx, PouId};
use ironplc_ir::Diagnostic;

use crate::access::{Access, Named};
use crate::compile::{CompileContext, FbFieldIndex, StringVarInfo, VarTypeInfo};
use crate::compile_call::standard_fb_layout;
use crate::compile_subscript::Subscript;
use crate::emit::Emitter;
use crate::field_access::{BodyField, InstanceField};
use crate::instance_arrays::{element, InstanceElement};

/// A field of a user-defined function block that holds an instance of a
/// block.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeldField {
    /// The field, of the block's lowered type.
    pub(crate) field: FieldIdx,
    /// The field's index.
    pub(crate) index: FbFieldIndex,
    /// The lowered POU of the block, as `user_fb_types` and
    /// `standard_blocks` know it.
    pub(crate) block: PouId,
}

/// A field of a user-defined function block that holds a string, a
/// structure or an array in a run of the data region of its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RegionField {
    /// The field, of the block's lowered type.
    pub(crate) field: FieldIdx,
    /// The field's index.
    pub(crate) index: FbFieldIndex,
    /// The descriptor that sizes the whole of the string, structure or
    /// array, which a copy into or out of it is sized by. A string's is the
    /// one-element array of strings it is reached as.
    pub(crate) desc_index: u16,
    /// Whether the field holds a string.
    pub(crate) string: bool,
}

/// A string field of a user-defined function block, which the block's body
/// and its methods reach at the offset its copy slot holds: the string, as
/// the one element of a one-element array of strings, through
/// `STR_LOAD_ARRAY_ELEM` and `STR_STORE_ARRAY_ELEM` (REQ-LOW-codegen-235).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StringField {
    /// The descriptor of the one-element array of strings the field is.
    pub(crate) desc_index: u16,
    /// How many code units the string holds.
    pub(crate) max_length: u16,
    /// The width of each code unit.
    pub(crate) char_width: CharWidth,
}

/// The copy slot of a field of a user-defined function block that holds an
/// instance, through which the block's body and its methods reach that
/// instance.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeldSlot {
    /// The field's copy slot, which holds the data region offset of the
    /// instance's fields while the body runs.
    pub(crate) var_index: VarIndex,
    /// The type ID of the instance's block.
    pub(crate) type_id: FbTypeId,
    /// The index of each field of the instance's block's lowered type.
    pub(crate) field_indices: HashMap<FieldIdx, FbFieldIndex>,
    /// The declared type of each field of the instance's block's lowered
    /// type.
    pub(crate) field_types: HashMap<FieldIdx, VarTypeInfo>,
}

/// Where an instance a call, a method call or a read or write of one of its
/// fields reaches is: what pushes the data region offset of its fields,
/// which `FB_CALL`, `METHOD_CALL`, `FB_LOAD_PARAM` and `FB_STORE_PARAM` take
/// from the stack.
pub(crate) enum InstanceAt<S> {
    /// The instance whose offset this slot holds: a variable the layout
    /// keeps.
    Slot(VarIndex),
    /// The instance that this field of the instance the body runs on
    /// holds.
    Held(BodyField),
    /// An element of an array of instances (`timers[i]`), whose offset its
    /// subscripts give (`instance_arrays.rs`).
    Element(Box<InstanceElement<S>>),
}

impl<S: Subscript> InstanceAt<S> {
    /// Pushes the offset of the instance's fields.
    pub(crate) fn emit_load(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        match self {
            InstanceAt::Slot(slot) => {
                emitter.emit_fb_load_instance(*slot);
                Ok(())
            }
            InstanceAt::Held(field) => {
                field.emit_instance(emitter);
                Ok(())
            }
            InstanceAt::Element(element) => element.emit_load(emitter, ctx),
        }
    }
}

/// An instance as a call of it, or a read or write of one of its fields,
/// reaches it: where it is, and its block's fields.
pub(crate) struct Reached<'c, S> {
    /// Where the instance is.
    pub(crate) at: InstanceAt<S>,
    /// The instance's block.
    pub(crate) block: InstanceBlock<'c>,
}

/// The block of an instance a call of it, or a read or write of one of its
/// fields, reaches: what `FB_CALL` dispatches on and its fields.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InstanceBlock<'c> {
    /// The type ID `FB_CALL` dispatches on.
    pub(crate) type_id: FbTypeId,
    /// The index of each field of the instance's block's lowered type.
    pub(crate) field_indices: &'c HashMap<FieldIdx, FbFieldIndex>,
    /// The declared type of each field of the instance's block's lowered
    /// type.
    pub(crate) field_types: &'c HashMap<FieldIdx, VarTypeInfo>,
}

/// The instance `name` is: one the layout keeps storage for, or one that a
/// field of a function block holds, which the block's body and its methods
/// reach through the field's copy slot; `None` when `name` is neither.
pub(crate) fn reached<'c, S>(ctx: &'c CompileContext, name: &Named) -> Option<Reached<'c, S>> {
    let (slot, block) = slot_of(ctx, name)?;
    let at = match ctx.fb_instance(name) {
        Some(_) => InstanceAt::Slot(slot),
        None => InstanceAt::Held(BodyField::in_slot(slot)),
    };
    Some(Reached { at, block })
}

/// The block of the instance `name` is, as [`reached`] gives it.
pub(crate) fn block_of<'c>(ctx: &'c CompileContext, name: &Named) -> Option<InstanceBlock<'c>> {
    slot_of(ctx, name).map(|(_, block)| block)
}

/// The slot that holds the offset of the instance `name` is, as [`reached`]
/// gives it, and its block.
pub(crate) fn slot_of<'c>(
    ctx: &'c CompileContext,
    name: &Named,
) -> Option<(VarIndex, InstanceBlock<'c>)> {
    if let Some(info) = ctx.fb_instance(name) {
        return Some((
            info.var_index,
            InstanceBlock {
                type_id: info.type_id,
                field_indices: &info.field_indices,
                field_types: &info.field_types,
            },
        ));
    }
    let held = ctx.held_slot(name)?;
    Some((
        held.var_index,
        InstanceBlock {
            type_id: held.type_id,
            field_indices: &held.field_indices,
            field_types: &held.field_types,
        },
    ))
}

/// The instance `access` is: one [`reached`] gives, or an element of an
/// array of instances the layout keeps as a variable (`timers[i]`,
/// [`element`]); `None` for any other access.
pub(crate) fn reached_access<'c, S: Clone>(
    ctx: &'c CompileContext,
    access: &Access<S>,
) -> Option<Reached<'c, S>> {
    match access {
        Access::Named(name) => reached(ctx, name),
        Access::Index(index) => {
            let Access::Named(array) = index.array.as_ref() else {
                return None;
            };
            element(ctx, array, index.subscripts.clone(), index.array.span())
        }
        Access::Field(_) | Access::Deref(_) => None,
    }
}

/// What the layout keeps for each instance of a block.
pub(crate) struct BlockLayout<'c> {
    /// The block's type ID, which `FB_CALL` dispatches on.
    pub(crate) type_id: FbTypeId,
    /// How many fields each instance has, one slot each.
    pub(crate) fields: usize,
    /// The fields that hold an instance. A standard block's hold none.
    pub(crate) held: &'c [HeldField],
    /// The fields that hold a string, a structure or an array in a run of
    /// their own. A standard block's hold none.
    pub(crate) regions: &'c [RegionField],
    /// The fields that hold an array of function block instances. A
    /// standard block's hold none.
    pub(crate) arrays: &'c [FbFieldIndex],
}

/// A byte offset into the data region: where the fields of an instance
/// start.
pub(crate) type DataOffset = u32;

/// An instance, a string, a structure or an array that a field holds in a
/// run of the data region of its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeldInstance {
    /// The data region offset of the fields of the instance whose field
    /// holds it.
    holder: DataOffset,
    /// The index of the field that holds it.
    index: FbFieldIndex,
    /// The data region offset of its own fields, or of the string, structure
    /// or array.
    data_offset: DataOffset,
    /// The header the setup writes at `data_offset`, when it is a string.
    header: Option<StringVarInfo>,
}

impl HeldInstance {
    /// The instance, structure or array at `data_offset`, which the field
    /// `index` of the instance whose fields are at `holder` holds.
    pub(crate) fn new(holder: DataOffset, index: FbFieldIndex, data_offset: DataOffset) -> Self {
        Self {
            holder,
            index,
            data_offset,
            header: None,
        }
    }

    /// The same run, when it holds the string `string`, whose header the
    /// setup writes.
    pub(crate) fn with_header(self, string: StringVarInfo) -> Self {
        Self {
            header: Some(string),
            ..self
        }
    }

    /// The same run and the instance whose field holds it, both `shift`
    /// bytes later in the data region; `None` when an offset overflows.
    pub(crate) fn shifted(&self, shift: u32) -> Option<Self> {
        let header = match &self.header {
            Some(header) => Some(StringVarInfo {
                data_offset: header.data_offset.checked_add(shift)?,
                ..header.clone()
            }),
            None => None,
        };
        Some(Self {
            holder: self.holder.checked_add(shift)?,
            index: self.index,
            data_offset: self.data_offset.checked_add(shift)?,
            header,
        })
    }
}

/// Where the instance, structure or array is that the field `index` of the
/// instance whose fields are at `holder` holds, among `held`: the offset of
/// its fields, or of the structure or array. `None` when that field holds
/// none of them.
pub(crate) fn held_at(
    held: &[HeldInstance],
    holder: DataOffset,
    index: FbFieldIndex,
) -> Option<DataOffset> {
    held.iter()
        .find(|held| held.holder == holder && held.index == index)
        .map(|held| held.data_offset)
}

/// The layout of the instances of the block whose lowered POU is `block`.
pub(crate) fn layout<'c>(ctx: &'c CompileContext, block: PouId) -> Option<BlockLayout<'c>> {
    if let Some(user_fb) = ctx.user_fb_type(block) {
        return Some(BlockLayout {
            type_id: user_fb.type_id,
            fields: user_fb.num_fields,
            held: &user_fb.held_fields,
            regions: &user_fb.region_fields,
            arrays: &user_fb.array_fields,
        });
    }
    let (type_id, fields, _) = standard_fb_layout(*ctx.standard_blocks.get(&block)?);
    Some(BlockLayout {
        type_id,
        fields,
        held: &[],
        regions: &[],
        arrays: &[],
    })
}

/// The layout of the instances of the block whose type ID is `type_id`.
pub(crate) fn layout_of_type<'c>(
    ctx: &'c CompileContext,
    type_id: FbTypeId,
) -> Option<BlockLayout<'c>> {
    if let Some(user_fb) = ctx
        .user_fb_types
        .values()
        .find(|user_fb| user_fb.type_id == type_id)
    {
        return Some(BlockLayout {
            type_id,
            fields: user_fb.num_fields,
            held: &user_fb.held_fields,
            regions: &user_fb.region_fields,
            arrays: &user_fb.array_fields,
        });
    }
    ctx.standard_blocks
        .values()
        .map(|standard| standard_fb_layout(*standard))
        .find(|(id, _, _)| *id == type_id)
        .map(|(_, fields, _)| BlockLayout {
            type_id,
            fields,
            held: &[],
            regions: &[],
            arrays: &[],
        })
}

/// Emits the stores that give each field that holds one of `instances` the
/// offset of that instance's fields, or of that string, structure or array:
/// the holder's offset pushed as the instance `FB_STORE_PARAM` stores in,
/// the held offset stored in the field, and the holder's offset popped; and
/// the header of each string, which leaves it empty (REQ-LOW-codegen-235).
pub(crate) fn emit_offsets(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    instances: &[HeldInstance],
) {
    for instance in instances {
        emit_offset(emitter, ctx, instance);
        if let Some(string) = &instance.header {
            emitter.emit_str_init(string.data_offset, string.max_length, string.char_width);
        }
    }
}

/// Emits the stores that give each field that holds one of `instances` the
/// offset of what it holds, as [`emit_offsets`] does, without the headers
/// of the strings: for a run copied whole from another whose strings
/// already have theirs.
pub(crate) fn emit_held_offsets(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    instances: &[HeldInstance],
) {
    for instance in instances {
        emit_offset(emitter, ctx, instance);
    }
}

/// Emits the store that gives the field that holds `instance` its offset:
/// the holder's offset pushed, the held offset stored in the field, and the
/// holder's offset popped.
fn emit_offset(emitter: &mut Emitter, ctx: &mut CompileContext, instance: &HeldInstance) {
    let holder = ctx.add_i32_constant(instance.holder as i32);
    emitter.emit_load_const_i32(holder);
    let data_offset = ctx.add_i32_constant(instance.data_offset as i32);
    emitter.emit_load_const_i32(data_offset);
    InstanceField::at(instance.index).emit_hold(emitter);
}

/// The headers of the strings `instances` holds, each moved by `shift`
/// bytes: for the setup of a copy of the run laid out `shift` bytes later.
pub(crate) fn headers_shifted(
    instances: &[HeldInstance],
    shift: u32,
) -> Option<Vec<StringVarInfo>> {
    instances
        .iter()
        .filter_map(|instance| instance.header.as_ref())
        .map(|header| {
            Some(StringVarInfo {
                data_offset: header.data_offset.checked_add(shift)?,
                ..header.clone()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emit_offsets_when_run_holds_string_then_writes_its_header_after_its_offset() {
        let string = StringVarInfo {
            data_offset: 40,
            max_length: 4,
            char_width: CharWidth::Narrow,
        };
        let held = [HeldInstance::new(0, 2, 40).with_header(string)];
        let mut ctx = CompileContext::new();
        let mut emitter = Emitter::new();
        let mut header = Emitter::new();
        header.emit_str_init(40, 4, CharWidth::Narrow);

        emit_offsets(&mut emitter, &mut ctx, &held);

        let header = header.bytecode().unwrap().to_vec();
        let emitted = emitter.bytecode().unwrap();
        assert!(emitted.ends_with(&header));
        assert!(emitted.len() > header.len());
    }

    #[test]
    fn held_at_when_holder_and_field_match_then_offset_of_what_it_holds() {
        let held = [HeldInstance::new(0, 2, 40), HeldInstance::new(40, 2, 96)];

        assert_eq!(held_at(&held, 40, 2), Some(96));
    }

    #[test]
    fn held_at_when_field_of_other_holder_then_none() {
        let held = [HeldInstance::new(0, 2, 40)];

        assert_eq!(held_at(&held, 40, 2), None);
    }
}
