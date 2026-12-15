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

use ironplc_ir::lowered::Program;
use ironplc_ir::lowered::{
    Expr, ExprKind, FieldIdx, Place as LoweredPlace, PouId, Projection, Stmt, StmtKind, StrExpr,
};
use ironplc_ir::SourceSpan;
use ironplc_ir::{Diagnostic, Label};

use super::aggregate::{emit_copy, emit_source, has_region};
use super::expr::emit_expr;
use super::instance_copy::{emit_instance_copy, instance_copy};
use super::place::variable_name;
use super::same_span;
use super::string::emit_assign_str;
use crate::access::Named;
use crate::compile::CompileContext;
use crate::compile_fb_call::FbCallSite;
use crate::emit::Emitter;
use crate::held_instances::{layout, reached};

/// The stores of a call's inputs and the call, at the head of a list of
/// lowered statements.
pub(super) struct CallSite<'s> {
    /// The instance, as this backend's layout keeps it.
    instance: Named,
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
    lowering: &Program,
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
        instance: variable_name(lowering, ctx, instance)?,
        inputs,
    })
}

/// The call site of `instance` with no inputs: a lone `FbCall`.
pub(super) fn bare_call<'s>(
    lowering: &Program,
    ctx: &CompileContext,
    instance: &LoweredPlace,
) -> Option<CallSite<'s>> {
    Some(CallSite {
        instance: variable_name(lowering, ctx, instance)?,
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
                let narrowed_by_site = reached(ctx, &call.instance)
                    .is_some_and(|info| info.field_types.contains_key(field));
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
    let Some(called) = variable_name(lowering, ctx, instance).and_then(|name| reached(ctx, &name))
    else {
        return false;
    };
    layout(ctx, block).is_some_and(|layout| layout.type_id == called.type_id)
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

/// Whether two steps of a path to an instance are the same step. An instance
/// is never an element of an array: a call names its instance by a variable.
fn same_projection(step: &Projection, other: &Projection) -> bool {
    match step {
        Projection::Field(field) => matches!(other, Projection::Field(f) if f == field),
        Projection::Deref => matches!(other, Projection::Deref),
        Projection::Index(_) => false,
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
