//! Reaching a place inside an instance that a field of the program instance
//! holds, as `init` reaches it, running in no body: a field of an instance
//! that another instance holds, `f.i.x`, and an element or field of a
//! structure or array field of an instance, `f.a[k]` or `f.i.s.x`
//! (REQ-LOW-codegen-227), and an element of an array of instances that a
//! field of an instance holds, `f.arr[k].x` (REQ-LOW-codegen-232).
//!
//! The layout keeps the fields of each instance a field holds, and the run of
//! each structure or array field, at a data offset it knows when it compiles
//! (`held_instances.rs`). The block's body reaches each through a copy slot
//! of the block's, which a call fills in. `init` fills in the same copy slot
//! with that offset before the store, and the store then reaches the place
//! as the block's body does.
//!
//! A copy slot only holds what a call gave it while the block's body runs,
//! and `init` runs before any body, so filling it in disturbs no call.

use ironplc_ir::lowered::{FieldIdx, Place, Program, Projection, TypeId, TypeKind};

use crate::access::Named;
use crate::compile::CompileContext;
use crate::emit::Emitter;
use crate::field_access::{body_instance_field, stored_field, BodyField};
use crate::held_instances::{block_of, held_at, layout_of_type, slot_of, DataOffset};

/// The variable a place inside a field of the program instance starts at, as
/// the block's body would reach it, and the copy slots `init` fills in first
/// for it to be reached so.
pub(super) struct InstancePath<'p> {
    /// The variable the rest of the place starts at: the program's field, or
    /// the copy slot of the innermost instance or structure or array field
    /// the place goes through.
    pub(super) name: Named,
    /// The type of what `name` holds.
    pub(super) ty: TypeId,
    /// The projections of the place after `name`.
    pub(super) rest: &'p [Projection],
    /// The copy slots to fill in, outermost first.
    pub(super) steps: Vec<Step>,
}

/// A copy slot `init` fills in with the data offset of the instance, or the
/// structure or array, that it reaches while the block's body runs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Step {
    data_offset: DataOffset,
    field: BodyField,
}

/// The variable the place `field` of the program instance of type `program`,
/// then `rest`, starts at: through each instance a field holds, and into the
/// structure or array field that ends the run of instances, if any. `None`
/// for a place the layout keeps no storage for.
pub(super) fn through_instances<'p>(
    lowering: &Program,
    ctx: &CompileContext,
    program: TypeId,
    field: FieldIdx,
    rest: &'p [Projection],
) -> Option<InstancePath<'p>> {
    let types = lowering.types();
    let mut path = InstancePath {
        name: stored_field(lowering, ctx, program, field)?,
        ty: types.fields(program)?.get(field.index() as usize)?.ty,
        rest,
        steps: Vec::new(),
    };
    let Some(instance) = ctx.fb_instance(&path.name) else {
        return Some(path);
    };
    let (held, mut offset) = (&instance.held, instance.data_offset);
    while let [Projection::Field(inner), after @ ..] = path.rest {
        // Only an instance's fields are reached through it.
        let Some(holder) = block_of(ctx, &path.name) else {
            break;
        };
        let block = layout_of_type(ctx, holder.type_id)?;
        // A scalar field is reached through the instance that holds it.
        // A whole structure or array field is reached through the instance
        // that holds it, as a copy into or out of it is. An element of an
        // array of instances a field holds is reached through the array, as
        // the block's body reaches it (REQ-LOW-codegen-232).
        let name = stored_field(lowering, ctx, path.ty, *inner);
        let holds = block.held.iter().any(|held| held.field == *inner)
            || (!after.is_empty() && block.regions.iter().any(|region| region.field == *inner))
            || (!after.is_empty()
                && name
                    .as_ref()
                    .is_some_and(|name| ctx.fb_array(name).is_some()));
        if !holds {
            break;
        }
        let name = name?;
        let index = *holder.field_indices.get(inner)?;
        offset = held_at(held, offset, index)?;
        // The slot an instance is reached through, or that holds the
        // offset of the structure or array.
        let slot = match slot_of(ctx, &name) {
            Some((slot, _)) => slot,
            None => ctx.var_index(&name).ok()?,
        };
        path.steps.push(Step {
            data_offset: offset,
            field: BodyField::in_slot(slot),
        });
        path.ty = types.fields(path.ty)?.get(inner.index() as usize)?.ty;
        path.name = name;
        path.rest = after;
    }
    Some(path)
}

/// The copy slots `init` fills in before a store into `place`, outermost
/// first: none for a place that goes through no instance a field holds and
/// no structure or array field of an instance.
pub(super) fn steps(lowering: &Program, ctx: &CompileContext, place: &Place) -> Vec<Step> {
    let types = lowering.types();
    let Some(root) = lowering.variables().get(place.root()) else {
        return Vec::new();
    };
    match body_instance_field(lowering, root.ty(), place.path()) {
        Some((program, field, rest))
            if matches!(types.kind(root.ty()), Some(TypeKind::Program { .. })) =>
        {
            through_instances(lowering, ctx, program, field, rest)
                .map(|path| path.steps)
                .unwrap_or_default()
        }
        Some(_) | None => Vec::new(),
    }
}

/// Fills in each copy slot of `steps` with its data offset.
pub(super) fn emit_steps(emitter: &mut Emitter, ctx: &mut CompileContext, steps: &[Step]) {
    for step in steps {
        let data_offset = ctx.add_i32_constant(step.data_offset as i32);
        emitter.emit_load_const_i32(data_offset);
        step.field.emit_hold(emitter);
    }
}
