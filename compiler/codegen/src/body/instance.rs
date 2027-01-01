//! The instance a lowered place is, for a call of it: a function block
//! call's instance and a method call's receiver ask [`instance_of`], and
//! [`Instance::emit_push`] pushes what the call takes.
//!
//! A call takes the data offset of the instance's fields from the stack
//! (`FB_CALL`, `METHOD_CALL`). What pushes it depends on where the instance
//! is, and this module is the one place that says which:
//!
//! - a variable the layout keeps, the instance a field of the instance the
//!   body runs on holds, or an element of an array of instances
//!   (`held_instances.rs`, `instance_arrays.rs`);
//! - an instance reached through the fields of another, `a.drive`
//!   (`nested_instance.rs`);
//! - the instance the body runs on, `THIS^` and `SUPER^`, whose fields are
//!   in the slots of the calling block until the body returns, so nothing
//!   is read from what is pushed for it.
//!
//! Which of them a call accepts is the call's to say: a function block call
//! is emitted for the first only (`fb_call.rs`), a method call for all
//! three (`method.rs`).

use ironplc_container::FbTypeId;
use ironplc_ir::lowered::{Place as LoweredPlace, PouId, Program, Projection};
use ironplc_ir::Diagnostic;

use super::current_pou;
use super::nested_instance::{emit_load, nested_instance, NestedInstance};
use super::place::{instance_access, LoweredAccess, LoweredSubscript};
use crate::body_order::block_of;
use crate::compile::CompileContext;
use crate::emit::Emitter;
use crate::held_instances::{reached_access, InstanceAt};

/// The instance a place is, as a call of it reaches it.
pub(super) enum Instance<'l> {
    /// The instance the body being compiled runs on. `block` is the block
    /// whose slots hold its fields while the body runs: the block the body,
    /// or the copy being compiled, runs for.
    Body { block: PouId },
    /// An instance the layout keeps as a variable, one a field of the
    /// instance the body runs on holds, or an element of an array of
    /// instances.
    Reached {
        /// The access that names the instance.
        access: LoweredAccess<'l>,
        /// What pushes the instance.
        at: InstanceAt<LoweredSubscript<'l>>,
        /// The type ID of the instance's block.
        type_id: FbTypeId,
    },
    /// An instance that a field holds (`a.drive`, `drive.inner`), reached
    /// through the instance that holds it.
    Nested(NestedInstance),
}

/// The instance `place` is, when this backend reaches it; `None` for any
/// other place.
pub(super) fn instance_of<'l>(
    lowering: &'l Program,
    ctx: &CompileContext,
    place: &'l LoweredPlace,
) -> Option<Instance<'l>> {
    if let Some(block) = body_block(lowering, ctx, place) {
        return Some(Instance::Body { block });
    }
    let reached = instance_access(lowering, ctx, place).and_then(|access| {
        let reached = reached_access(ctx, &access)?;
        Some(Instance::Reached {
            at: reached.at,
            type_id: reached.block.type_id,
            access,
        })
    });
    // An instance a field holds. One through a reference is not reached:
    // the instance it refers to may be the one whose body is running, whose
    // fields are in its block's slots until the body returns, which a call
    // would copy over (issue 2120).
    match reached {
        Some(instance) => Some(instance),
        None => Some(Instance::Nested(nested_instance(lowering, ctx, place)?.0)),
    }
}

impl Instance<'_> {
    /// Pushes the instance, as a call takes it: the data offset of its
    /// fields.
    pub(super) fn emit_push(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        match self {
            Instance::Reached { at, .. } => at.emit_load(emitter, ctx)?,
            Instance::Nested(instance) => emit_load(emitter, instance, &[]),
            // A call on the instance the body runs on copies no field of
            // it, so what stands for the instance is never read.
            Instance::Body { .. } => {
                let zero = ctx.add_i32_constant(0);
                emitter.emit_load_const_i32(zero);
            }
        }
        Ok(())
    }
}

/// The block whose slots hold the fields of `place` while the body being
/// compiled runs: the block the body, or the copy being compiled, runs for,
/// when `place` is the instance the body runs on (`this^`) and the layout
/// keeps that block; `None` for any other place.
fn body_block(lowering: &Program, ctx: &CompileContext, place: &LoweredPlace) -> Option<PouId> {
    let pou = current_pou(ctx)?;
    let parts = lowering.parts(pou)?;
    let whole_instance = matches!(place.path(), [Projection::Deref]);
    if parts.instance != Some(place.root()) || !whole_instance {
        return None;
    }
    let block = match &ctx.copy {
        Some(copy) => copy.block,
        None => block_of(lowering, pou)?,
    };
    ctx.user_fb_type(block).map(|_| block)
}
