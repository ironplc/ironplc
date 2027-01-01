//! Emits a lowered `Copy` of a whole function block instance (`f := g`,
//! `f := g.ob`, `g.ob := f`).
//!
//! An instance's slot holds the data region offset of its fields, so storing
//! one slot in the other would make the destination an alias of the source.
//! A `Copy` gives the destination the source's values in storage of its own
//! (REQ-LOW-codegen-165), so the backend copies the instance field by field,
//! each read from one instance and stored in the other (`field_access.rs`):
//! every field of the block, its inputs, outputs and
//! variables, and for a standard block the fields the VM's block keeps for
//! itself, such as a timer's start time. A field is one slot, so each is
//! copied whole, except a field that holds an instance: its slot holds the
//! offset of that instance's fields (`held_instances.rs`), so the instance
//! it holds is copied in turn, into the one the destination's field holds.
//! A field that holds a structure or an array in a run of its own holds that
//! run's offset the same way, so the run is copied, with `COPY_REGION`, into
//! the one the destination's field holds, whose offset it first takes in
//! the scope's region scratch slot (REQ-LOW-codegen-220).
//!
//! An instance is copied when this backend reaches it: as a variable, or as
//! the instance a field of one it reaches holds, to any depth (`g.ob`,
//! `h.og.ob`). Only an instance it reaches as a variable is called
//! (`fb_call.rs`).
//! In a function block's body or method, the instance that a field of the
//! instance it works on holds is reached too (`ob := loc`): the call copies
//! that instance's fields into the body's slots and back (`compile_fn.rs`),
//! so the field's slot holds the offset of the instance it holds.
//!
//! A `Copy` is taken for one of instances only when its places are function
//! block instances.

use ironplc_container::{FbTypeId, VarIndex};
use ironplc_ir::lowered::Program;
use ironplc_ir::lowered::{Place as LoweredPlace, Projection, TypeKind};

use super::nested_instance::{emit_load, held_by_current, nested_instance, NestedInstance};
use super::place::field_path;
use crate::compile::{CompileContext, FbFieldIndex};
use crate::emit::Emitter;
use crate::field_access::InstanceField;
use crate::held_instances::{layout, layout_of_type};
use ironplc_ir::Diagnostic;

/// The copy of one instance to another of its block.
pub(super) struct InstanceCopy {
    dst: NestedInstance,
    src: NestedInstance,
    /// What copies each field, in order.
    steps: Vec<Step>,
    /// The scope's region scratch slot, which a [`Step::Region`] takes the
    /// destination's run's offset in.
    scratch: Option<VarIndex>,
}

/// One step of a copy, taken with the destination's instance on the stack.
enum Step {
    /// Copies the field, one slot, from the source's instance.
    Field(FbFieldIndex),
    /// Pushes the instance the field holds, which the steps up to the
    /// matching `Leave` copy into from the instance the source's field
    /// holds.
    Enter(FbFieldIndex),
    /// Pops the instance the last `Enter` pushed.
    Leave,
    /// Copies the structure or array the field holds in a run of its own,
    /// sized by the descriptor `desc_index`, from the run the source's field
    /// holds.
    Region {
        field: FbFieldIndex,
        desc_index: u16,
    },
}

/// The copy of `src` to `dst` when both are instances this backend reaches,
/// of one block. `None` for any other `Copy`.
pub(super) fn instance_copy(
    lowering: &Program,
    ctx: &CompileContext,
    dst: &LoweredPlace,
    src: &LoweredPlace,
) -> Option<InstanceCopy> {
    // A `Copy`'s places have one type.
    if !matches!(
        lowering.types().kind(dst.ty()),
        Some(TypeKind::FunctionBlock { .. })
    ) {
        return None;
    }
    let (dst, block) = nested_instance(lowering, ctx, dst)?;
    let (src, src_block) = nested_instance(lowering, ctx, src)?;
    if block != src_block {
        return None;
    }
    let mut steps = Vec::new();
    plan(ctx, block, &mut steps)?;
    let scratch = ctx.region_scratch();
    let copies_region = steps.iter().any(|step| matches!(step, Step::Region { .. }));
    if copies_region && scratch.is_none() {
        return None;
    }
    Some(InstanceCopy {
        dst,
        src,
        steps,
        scratch,
    })
}

/// Emits `copy`: the destination pushed once, then for each field the
/// source's field loaded and stored in the destination's, the instance the
/// field holds copied in turn, or the run the field holds copied into the
/// destination's, then the destination popped.
pub(super) fn emit_instance_copy(
    emitter: &mut Emitter,
    copy: &InstanceCopy,
) -> Result<(), Diagnostic> {
    emit_load(emitter, &copy.dst, &[]);
    let mut entered = Vec::new();
    for step in &copy.steps {
        match step {
            Step::Field(field) => {
                let field = InstanceField::at(*field);
                emit_load(emitter, &copy.src, &entered);
                field.emit_load(emitter);
                field.emit_store_keeping(emitter);
            }
            Step::Enter(field) => {
                InstanceField::at(*field).emit_held_keeping(emitter);
                entered.push(*field);
            }
            Step::Leave => {
                emitter.emit_pop();
                entered.pop();
            }
            Step::Region { field, desc_index } => {
                // The source's run's offset under the destination's
                // instance, then the destination's run's offset in the
                // scratch slot, which `COPY_REGION` copies into.
                let field = InstanceField::at(*field);
                emit_load(emitter, &copy.src, &entered);
                field.emit_held(emitter);
                emitter.emit_swap();
                field.emit_held_keeping(emitter);
                let Some(scratch) = copy.scratch else {
                    return Err(Diagnostic::internal_error());
                };
                emitter.emit_store_var_i32(scratch);
                emitter.emit_swap();
                emitter.emit_copy_region(scratch, *desc_index, *desc_index);
            }
        }
    }
    emitter.emit_pop();
    Ok(())
}

/// Whether `place` is the whole of a field of the instance a function
/// block's body or method works on, and the field holds an instance.
pub(super) fn holds_instance(
    lowering: &Program,
    ctx: &CompileContext,
    place: &LoweredPlace,
) -> bool {
    matches!(place.path(), [Projection::Deref, Projection::Field(_)])
        && field_path(lowering, ctx, place)
            .is_some_and(|(name, _)| held_by_current(lowering, ctx, place, &name).is_some())
}

/// Appends to `steps` the steps that copy each field of an instance of the
/// block whose type ID is `block`. `None` when the layout keeps no instance
/// of it. A block has at most `MAX_USER_FB_FIELDS` fields
/// (REQ-LOW-codegen-191), so each field's index fits the byte that
/// `FB_LOAD_PARAM` and `FB_STORE_PARAM` name it by.
fn plan(ctx: &CompileContext, block: FbTypeId, steps: &mut Vec<Step>) -> Option<()> {
    let instances = layout_of_type(ctx, block)?;
    // An array of instances a field holds is not copied yet: copying the
    // field's slot would make the destination's array the source's.
    if !instances.arrays.is_empty() {
        return None;
    }
    for field in 0..instances.fields {
        let field = FbFieldIndex::try_from(field).ok()?;
        let region = instances
            .regions
            .iter()
            .find(|region| region.index == field);
        match instances.held.iter().find(|held| held.index == field) {
            Some(held) => {
                steps.push(Step::Enter(field));
                plan(ctx, layout(ctx, held.block)?.type_id, steps)?;
                steps.push(Step::Leave);
            }
            None => steps.push(match region {
                Some(region) => Step::Region {
                    field,
                    desc_index: region.desc_index,
                },
                None => Step::Field(field),
            }),
        }
    }
    Some(())
}
