//! Listing the variables a reference can name, where a body makes the
//! reference.
//!
//! The VM follows a reference only to a variable the object table lists
//! (`objects.rs`), so each place a body makes a reference lists what the
//! reference names: a variable by its slot, a string variable by its run,
//! and an array or a structure by its run. The slot of an array or a
//! structure holds the offset of its run, and the VM follows a reference to
//! the slot only to a run the table lists, so a reference to the whole
//! variable lists both.

use ironplc_ir::lowered::{Place as LoweredPlace, Program, TypeId};

use crate::access::{Access, Named, Stored};
use crate::compile::CompileContext;
use crate::layout::declarations::held;
use crate::layout::pous::copy_slot_position;
use crate::objects::value_form;

/// The type of what the variable `stored` holds. An output or the result
/// of a function or method is a reference to the caller's place in the
/// lowered program, and this backend keeps its value in the variable's own
/// slot, so it holds what that reference refers to.
fn stored_type(lowering: &Program, stored: Stored) -> Option<TypeId> {
    match stored {
        Stored::Var(var) => held(lowering, var),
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
/// header starts, and any other by its slot, with its runs when the slot
/// holds the offset of one.
///
/// A variable the table has no held type for is not listed. No instruction
/// follows a reference to one: it is a function block instance, which this
/// backend reaches through no reference.
pub(super) fn list_variable(ctx: &mut CompileContext, lowering: &Program, name: &Named) {
    // The slot of a `VAR_IN_OUT` parameter holds the reference its caller
    // made, which is passed on: what it names was listed where it was made.
    if ctx.in_out_ref_slot(name).is_some() {
        return;
    }
    let types = lowering.types();
    let Some(ty) = stored_type(lowering, name.stored) else {
        return;
    };
    if let Some(data_offset) = ctx.string_var(name).map(|string| string.data_offset) {
        ctx.objects.list_run(types, data_offset, ty);
        return;
    }
    let Ok(index) = ctx.var_index(name) else {
        return;
    };
    ctx.objects.list_slot(types, index, ty);
    // The slot of a variable that is not one value holds the offset of the
    // variable's run.
    if value_form(types, ty).is_none() {
        for data_offset in runs_of(ctx, lowering, name) {
            ctx.objects.list_run(types, data_offset, ty);
        }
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
/// byte of ([`runs_of`]).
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
    let Some(ty) = stored_type(lowering, root.stored) else {
        return;
    };
    for data_offset in runs_of(ctx, lowering, root) {
        ctx.objects.list_run(lowering.types(), data_offset, ty);
    }
}

/// Where the runs of the array, structure or string variable `root` start
/// in the data region. A variable of a function block has a run in each
/// instance of the block, and of each block that extends it, and all of
/// them are given: the body runs on any of them. A variable the layout
/// keeps no run for has none.
fn runs_of(ctx: &CompileContext, lowering: &Program, root: &Named) -> Vec<u32> {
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
        return vec![data_offset];
    }
    let Stored::Field(block, field) = root.stored else {
        return Vec::new();
    };
    copy_slot_position(lowering.types(), block, field)
        .and_then(|position| ctx.field_runs.get(&(block, position)))
        .cloned()
        .unwrap_or_default()
}
