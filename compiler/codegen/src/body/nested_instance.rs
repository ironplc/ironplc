//! An instance this backend reaches through the fields of another: the
//! instance a variable is, or one that a field of the instance the body
//! works on holds, then the instance that each field on the place's path
//! holds in turn (`g.ob`, `h.og.ob`).
//!
//! A field that holds an instance holds the offset of that instance's fields
//! (`held_instances.rs`), so the instance is loaded by loading the outer
//! instance and then, for each field, the field with `FB_LOAD_PARAM`.

use crate::access::{Named, Stored};
use ironplc_container::{FbTypeId, VarIndex};
use ironplc_ir::lowered::Program;
use ironplc_ir::lowered::{Place as LoweredPlace, Projection};

use super::place::field_path;
use super::slot_copy::is_block_reference;
use crate::compile::{CompileContext, FbFieldIndex};
use crate::emit::Emitter;
use crate::held_instances::{layout, layout_of_type, InstanceAt};

/// An instance this backend reaches: the instance at `at`, or the instance
/// that its field `fields[0]` holds, then the one that field `fields[1]` of
/// that instance holds, and so on.
pub(super) struct NestedInstance {
    at: InstanceAt,
    fields: Vec<FbFieldIndex>,
}

/// The instance `place` is, when this backend reaches it, and the type ID of
/// its block.
pub(super) fn nested_instance(
    lowering: &Program,
    ctx: &CompileContext,
    place: &LoweredPlace,
) -> Option<(NestedInstance, FbTypeId)> {
    let (name, path) = field_path(lowering, ctx, place)?;
    let (slot, mut block) = match ctx.fb_instance(&name) {
        Some(instance) => (instance.var_index, instance.type_id),
        None => held_by_current(lowering, ctx, place, &name)?,
    };
    let mut fields = Vec::new();
    for field in path {
        let held = layout_of_type(ctx, block)?
            .held
            .iter()
            .find(|held| held.field == field)?;
        block = layout(ctx, held.block)?.type_id;
        fields.push(held.index);
    }
    Some((
        NestedInstance {
            at: InstanceAt::Slot(slot),
            fields,
        },
        block,
    ))
}

/// The slot of the field `name` of the instance a function block's body or
/// method works on, and the type ID of the block of the instance the field
/// holds, when `place` is in that field and the field holds an instance.
pub(super) fn held_by_current(
    lowering: &Program,
    ctx: &CompileContext,
    place: &LoweredPlace,
    name: &Named,
) -> Option<(VarIndex, FbTypeId)> {
    if !matches!(place.path(), [Projection::Deref, Projection::Field(_), ..]) {
        return None;
    }
    let root = lowering.variables().get(place.root())?;
    if !is_block_reference(lowering.types(), root.ty()) {
        return None;
    }
    // The current body is the block's, or one of its methods'.
    let current = super::current_pou(ctx)?;
    let block = lowering.pous().method_of(current).unwrap_or(current);
    let Stored::Field(_, field) = name.stored else {
        return None;
    };
    let held = layout(ctx, block)?
        .held
        .iter()
        .find(|held| held.field == field)?;
    Some((ctx.var_index(name).ok()?, layout(ctx, held.block)?.type_id))
}

/// Emits the load of the instance `instance` is, then of the instance that
/// each of its fields `entered` holds in turn.
pub(super) fn emit_load(
    emitter: &mut Emitter,
    instance: &NestedInstance,
    entered: &[FbFieldIndex],
) {
    instance.at.emit_load(emitter);
    for field in instance.fields.iter().chain(entered) {
        emitter.emit_fb_load_param(*field);
        emitter.emit_swap();
        emitter.emit_pop();
    }
}
