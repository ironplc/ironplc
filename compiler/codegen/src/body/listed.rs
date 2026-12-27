//! Listing the variables a reference can name, where a body makes the
//! reference.
//!
//! The VM follows a reference only to a variable the object table lists
//! (`objects.rs`), so each place a body makes a reference lists what the
//! reference names: a variable by its slot, a string variable by its run,
//! and an array or a structure by its run when the reference names an
//! element or a field of it.

use ironplc_ir::lowered::{Place as LoweredPlace, Program, TypeId};

use crate::access::{Access, Named, Stored};
use crate::compile::CompileContext;
use crate::layout::pous::copy_slot_position;

/// The type the variable `stored` is declared with.
fn stored_type(lowering: &Program, stored: Stored) -> Option<TypeId> {
    match stored {
        Stored::Var(var) => Some(lowering.variables().get(var)?.ty()),
        Stored::Field(instance, field) => Some(
            lowering
                .types()
                .fields(instance)?
                .get(field.index() as usize)?
                .ty,
        ),
    }
}

/// Lists the variable `name`, which a reference names whole
/// (`compile_reference::reference_to`): a string variable by the run its
/// header starts, and any other by its slot.
///
/// A variable the table has no held type for is not listed. No instruction
/// follows a reference to one: it is a function block instance, which this
/// backend reaches through no reference.
pub(super) fn list_variable(ctx: &mut CompileContext, lowering: &Program, name: &Named) {
    let types = lowering.types();
    let Some(ty) = stored_type(lowering, name.stored) else {
        return;
    };
    if let Some(data_offset) = ctx.string_var(name).map(|string| string.data_offset) {
        ctx.objects.list_run(types, data_offset, ty);
    } else if let Ok(index) = ctx.var_index(name) {
        ctx.objects.list_slot(types, index, ty);
    }
}

/// Lists the runs of the variable that `place` is an element or a field
/// of ([`list_runs`]).
pub(super) fn list_runs_of(ctx: &mut CompileContext, lowering: &Program, place: &LoweredPlace) {
    if let Some(access) = super::place::access(lowering, ctx, place) {
        list_runs(ctx, lowering, &access);
    }
}

/// Lists the runs of the variable that `access` is an element or a field
/// of, to any depth, which a reference to that element or field names a
/// byte of. A variable of a function block has a run in each instance of
/// the block, and of each block that extends it, and all of them are
/// listed: the body runs on any of them.
fn list_runs<S>(ctx: &mut CompileContext, lowering: &Program, access: &Access<S>) {
    let mut access = access;
    let root = loop {
        match access {
            Access::Named(name) => break name,
            Access::Field(field) => access = &field.record,
            Access::Index(index) => access = &index.array,
            // What a reference refers to was listed where the reference
            // was made.
            Access::Deref(_) => return,
        }
    };
    let types = lowering.types();
    let Some(ty) = stored_type(lowering, root.stored) else {
        return;
    };
    let fixed = ctx
        .array_var(root)
        .and_then(|array| array.data_offset)
        .or_else(|| {
            ctx.struct_var(root)
                .and_then(|structure| structure.data_offset)
        })
        .or_else(|| {
            ctx.struct_array_var(root)
                .and_then(|array| array.data_offset)
        });
    if let Some(data_offset) = fixed {
        ctx.objects.list_run(types, data_offset, ty);
        return;
    }
    let Stored::Field(block, field) = root.stored else {
        return;
    };
    let Some(position) = copy_slot_position(types, block, field) else {
        return;
    };
    let starts = ctx
        .field_runs
        .get(&(block, position))
        .cloned()
        .unwrap_or_default();
    for data_offset in starts {
        ctx.objects.list_run(types, data_offset, ty);
    }
}
