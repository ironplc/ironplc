//! Emits a lowered function block call.
//!
//! A call lowers to the stores of its inputs to the instance's fields, an
//! `FbCall`, then the stores of its outputs (REQ-LOW-lowering-069), each
//! with the call's span. The stores of the inputs and the call are emitted
//! through `FbCallSite` (`compile_fb_call.rs`): the instance pushed once,
//! each input stored in its field, then the call and the instance popped.
//! The VM copies the instance's fields in and out around the body for every
//! statement of it, as "One field model per body" requires until issue 2120
//! lands. The outputs are ordinary stores.
//!
//! An input is a value, a string or a structure or array, stored by an
//! `Assign`, an `AssignStr` or a `Copy`. `FB_STORE_PARAM` stores in the
//! field's slot the value, or the region offset of a structure or array that
//! has no run of its own (`place::instance_slot`). A string input is stored
//! into the run its field holds (`string.rs`, REQ-LOW-codegen-229), a
//! structure or array input whose field has a run of its own is copied into
//! that run (`aggregate.rs`), and an instance input into the instance its
//! field holds (`instance_copy.rs`).

use ironplc_container::FbTypeId;
use ironplc_ir::lowered::Program;
use ironplc_ir::lowered::{
    Expr, ExprKind, FieldIdx, Place as LoweredPlace, PouId, Projection, Stmt, StmtKind, StrExpr,
};
use ironplc_ir::SourceSpan;
use ironplc_ir::{Diagnostic, Label};

use super::aggregate::{emit_copy, emit_source, has_region};
use super::expr::emit_expr;
use super::instance::{instance_of, Instance};
use super::instance_copy::{emit_instance_copy, instance_copy};
use super::place::LoweredAccess;
use super::same_span;
use super::string::emit_assign_str;
use crate::compile::CompileContext;
use crate::compile_fb_call::FbCallSite;
use crate::emit::Emitter;
use crate::held_instances::layout;

/// The stores of a call's inputs and the call, at the head of a list of
/// lowered statements.
pub(super) struct CallSite<'s> {
    /// The instance, as this backend's layout reaches it: a variable, or an
    /// element of an array of instances.
    instance: LoweredAccess<'s>,
    /// Each input's field, of the instance's lowered type, and what is
    /// stored in it, in order.
    inputs: Vec<(FieldIdx, Input<'s>)>,
}

/// What a call stores in one of its inputs.
enum Input<'s> {
    /// A value, by an `Assign`.
    Value(&'s Expr),
    /// A string, by an `AssignStr` to the field, `place`.
    Str {
        place: &'s LoweredPlace,
        value: &'s StrExpr,
    },
    /// The structure, array or instance at a place, `src`, by a `Copy` to
    /// the field, `dst`.
    Copy {
        dst: &'s LoweredPlace,
        src: &'s LoweredPlace,
    },
}

impl CallSite<'_> {
    /// How many statements the call site is: its inputs and the call.
    pub(super) fn len(&self) -> usize {
        self.inputs.len() + 1
    }
}

/// The call site at the head of `stmts`: stores to fields of one instance,
/// then an `FbCall` of that instance, all with the call's span. `None` when
/// `stmts` does not start with one, as when a source assignment to a field
/// comes before a separate call.
pub(super) fn call_site<'s>(
    lowering: &'s Program,
    ctx: &CompileContext,
    stmts: &'s [Stmt],
) -> Option<CallSite<'s>> {
    let span = stmts.first()?.span();
    let call_at = stmts.iter().position(|stmt| {
        !matches!(
            stmt.kind(),
            StmtKind::Assign { .. } | StmtKind::AssignStr { .. } | StmtKind::Copy { .. }
        ) || !same_span(stmt.span(), span)
    })?;
    let call = &stmts[call_at];
    let StmtKind::FbCall { instance, .. } = call.kind() else {
        return None;
    };
    if !same_span(call.span(), span) {
        return None;
    }
    let inputs = stmts[..call_at]
        .iter()
        .map(|stmt| input(instance, stmt))
        .collect::<Option<Vec<_>>>()?;
    Some(CallSite {
        instance: called(lowering, ctx, instance)?.0,
        inputs,
    })
}

/// The call site of `instance` with no inputs: a lone `FbCall`.
pub(super) fn bare_call<'s>(
    lowering: &'s Program,
    ctx: &CompileContext,
    instance: &'s LoweredPlace,
) -> Option<CallSite<'s>> {
    Some(CallSite {
        instance: called(lowering, ctx, instance)?.0,
        inputs: Vec::new(),
    })
}

/// Emits the call site `call`, whose span is `span`.
pub(super) fn emit_call_site(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    lowering: &Program,
    call: &CallSite<'_>,
    span: &SourceSpan,
) -> Result<(), Diagnostic> {
    let site = FbCallSite::open(emitter, ctx, &call.instance, span)?;
    for (field, input) in &call.inputs {
        match input {
            Input::Value(value) => {
                // `store_input` narrows a value to a field it records the
                // type of, so the narrowing lowering made
                // (REQ-LOW-lowering-046) is left to it rather than emitted
                // twice.
                let narrowed_by_site = site.narrows(*field);
                let value = match untruncated(value) {
                    Some(inner) if narrowed_by_site => inner,
                    Some(_) | None => value,
                };
                emit_expr(emitter, ctx, lowering, value)?;
            }
            // A string into the run the field holds, which the store reaches
            // through the instance itself.
            Input::Str { place, value } => {
                emit_assign_str(emitter, ctx, lowering, place, value, span)?;
                continue;
            }
            Input::Copy { dst, src } => {
                // An instance is copied into the instance the field holds.
                if let Some(copy) = instance_copy(lowering, ctx, dst, src) {
                    emit_instance_copy(emitter, &copy)?;
                    continue;
                }
                // A structure or array into the run the field holds, which
                // the copy reaches through the instance itself.
                if has_region(lowering, ctx, dst) {
                    emit_copy(emitter, ctx, lowering, dst, src, span)?;
                    continue;
                }
                emit_source(emitter, ctx, lowering, src, span)?
            }
        }
        site.store_input(emitter, *field, span)?;
    }
    site.close(emitter, ctx);
    Ok(())
}

/// Whether this backend calls `block` on `instance`: an instance it reaches
/// as a variable, or one that a field of the block whose body it compiles
/// holds, of the user-defined block whose body it compiled for `block`, or
/// of the VM's block for the standard block `block` is named after.
///
/// Lowering does not generate the standard blocks yet (issue 2288), so a
/// standard block's POU has no body in the lowered program, and `FB_CALL`
/// runs the VM's block on the instance.
pub(super) fn reaches_block(
    lowering: &Program,
    ctx: &CompileContext,
    instance: &LoweredPlace,
    block: PouId,
) -> bool {
    let Some((_, type_id)) = called(lowering, ctx, instance) else {
        return false;
    };
    layout(ctx, block).is_some_and(|layout| layout.type_id == type_id)
}

/// The access that names the instance `place` is, and the type ID of its
/// block, when a function block call reaches it: a variable, an instance a
/// field of the instance the body runs on holds, or an element of an array
/// of instances. An instance reached through the fields of another, and the
/// instance the body runs on, are not called yet.
fn called<'l>(
    lowering: &'l Program,
    ctx: &CompileContext,
    place: &'l LoweredPlace,
) -> Option<(LoweredAccess<'l>, FbTypeId)> {
    match instance_of(lowering, ctx, place)? {
        Instance::Reached {
            access, type_id, ..
        } => Some((access, type_id)),
        Instance::Body { .. } | Instance::Nested(_) => None,
    }
}

/// The internal error for a call `can_emit` should have rejected.
pub(super) fn no_instance(span: &SourceSpan) -> Diagnostic {
    Diagnostic::internal_error_at(Label::span(
        span.clone(),
        "A lowered function block call has no instance",
    ))
}

/// The field of `instance` that `stmt` stores in, and what it stores; `None`
/// when `stmt` stores in no field of `instance`.
fn input<'s>(instance: &LoweredPlace, stmt: &'s Stmt) -> Option<(FieldIdx, Input<'s>)> {
    let (place, input) = match stmt.kind() {
        StmtKind::Assign { place, value } => (place, Input::Value(value)),
        StmtKind::AssignStr { place, value } => (place, Input::Str { place, value }),
        StmtKind::Copy { dst, src } => (dst, Input::Copy { dst, src }),
        StmtKind::AssignBits { .. }
        | StmtKind::Call { .. }
        | StmtKind::FbCall { .. }
        | StmtKind::If { .. }
        | StmtKind::Case { .. }
        | StmtKind::For { .. }
        | StmtKind::Loop { .. }
        | StmtKind::Exit(_)
        | StmtKind::Continue(_)
        | StmtKind::Return => return None,
    };
    let (Projection::Field(field), prefix) = place.path().split_last()? else {
        return None;
    };
    let of_instance = place.root() == instance.root()
        && prefix.len() == instance.path().len()
        && prefix
            .iter()
            .zip(instance.path())
            .all(|(step, other)| same_projection(step, other));
    of_instance.then_some((*field, input))
}

/// Whether two steps of a path to an instance are the same step. Lowering
/// gives the instance of a call of an element of an array of instances
/// subscripts that are constants or reads of temporaries
/// (REQ-LOW-lowering-230), so an index is the same when each subscript is
/// the same constant or a read of the same whole variable.
fn same_projection(step: &Projection, other: &Projection) -> bool {
    match step {
        Projection::Field(field) => matches!(other, Projection::Field(f) if f == field),
        Projection::Deref => matches!(other, Projection::Deref),
        Projection::Index(index) => {
            let Projection::Index(other) = other else {
                return false;
            };
            index.subscripts().len() == other.subscripts().len()
                && index
                    .subscripts()
                    .iter()
                    .zip(other.subscripts())
                    .all(|(subscript, other)| same_subscript(subscript, other))
        }
    }
}

/// Whether two subscripts are the same constant, or reads of the same whole
/// variable.
fn same_subscript(subscript: &Expr, other: &Expr) -> bool {
    match (subscript.kind(), other.kind()) {
        (ExprKind::Const(value), ExprKind::Const(other)) => value == other,
        (ExprKind::Read(place), ExprKind::Read(other)) => {
            place.root() == other.root() && place.path().is_empty() && other.path().is_empty()
        }
        _ => false,
    }
}

/// What `expr` narrows, when it is a `Truncate`.
fn untruncated(expr: &Expr) -> Option<&Expr> {
    match expr.kind() {
        ExprKind::Truncate { value, .. } => Some(value),
        ExprKind::Const(_)
        | ExprKind::Read(_)
        | ExprKind::Convert(_)
        | ExprKind::ConvertChecked(_)
        | ExprKind::Unary { .. }
        | ExprKind::Binary { .. }
        | ExprKind::Compare { .. }
        | ExprKind::ShortCircuit { .. }
        | ExprKind::Call { .. }
        | ExprKind::InPlaceCall(_)
        | ExprKind::Store { .. }
        | ExprKind::RefTo(_)
        | ExprKind::Null => None,
    }
}
