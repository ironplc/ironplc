//! Each body's prologue from the lowered program (REQ-LOW-codegen-202): for
//! each declaration that starts again on every call, in declaration order,
//! then a function's or method's result, the setup of the storage this
//! backend gives it on every call, then the statements of the lowered
//! prologue that store its starting value.
//!
//! The setup is a string's header, which empties the string, and a
//! structure's or an array's data-region offset and the headers of the
//! strings it holds: a function's or method's structure or array `VAR`,
//! `VAR_TEMP` or result, a block's structure or array `VAR_TEMP`, and a
//! program's. A function block instance that starts again, a function's or
//! method's `VAR` or `VAR_TEMP` and a block's or program's `VAR_TEMP`, starts
//! in its initial state, as it starts when the program is loaded: its fields
//! and those of the instances they hold are zeroed, a standard block's
//! hidden state with them, and their offsets stored again
//! ([`emit_zeroed`]). Its starting values are then stored at the data offsets
//! its static run gives them (`static_place.rs`), or, when it has a
//! template of its initial state, copied from that (`template.rs`). One this
//! layout keeps no storage for is not supported yet (P9999).
//!
//! Before them, each structure or array `VAR_INPUT` of a function or method
//! is copied in from the argument the call passes (REQ-LOW-codegen-206).
//!
//! The prologue runs over whatever the last call left, so every store is
//! emitted, whatever its value, but an empty string's into a whole string
//! variable, which its setup has just emptied, and one into an instance that
//! leaves its storage cleared, which its setup has just zeroed.
//!
//! A starting value lowering does not express yet, or a store this backend
//! does not emit yet, is not supported yet (P9999).

use ironplc_ir::lowered::{Declaration, Program};
use ironplc_ir::lowered::{
    Place, PouId, Projection, Section, Stmt, StmtKind, StrExprKind, TypeId, TypeKind,
};
use ironplc_ir::{Diagnostic, Label};

use crate::access::{Named, Stored};
use crate::compile::{CompileContext, FbFieldIndex};
use crate::emit::Emitter;
use crate::field_access::InstanceField;
use crate::layout::pous::named;

use super::static_place::{emit_static_stores, static_store};

/// Whether the current body has a prologue: a program or a function block
/// has one only when it declares a `VAR_TEMP`.
pub(crate) fn restarts(ctx: &CompileContext) -> Result<bool, Diagnostic> {
    let pou = super::current_pou(ctx).ok_or_else(Diagnostic::internal_error)?;
    Ok(!restarting(ctx.lowering()?, pou)
        .ok_or_else(Diagnostic::internal_error)?
        .is_empty())
}

/// Emits the prologue of the current body, from the lowered program: its
/// declarations that start again on every call and, for a function or a
/// method that returns a value, its result.
pub(crate) fn emit_prologue(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
) -> Result<(), Diagnostic> {
    let lowering = ctx.lowering()?;
    emit(emitter, ctx, lowering)
}

/// The variables of `pou` that start again on every call, in declaration
/// order: a function's or a method's `VAR`, `VAR_TEMP` and `VAR_OUTPUT`,
/// and a program's or a function block's `VAR_TEMP`.
pub(super) fn restarting(lowering: &Program, pou: PouId) -> Option<Vec<Named>> {
    let called = lowering.pous().function(pou).is_some();
    let variables = lowering.variables();
    let mut restarting = Vec::new();
    for declaration in lowering.declarations(pou)? {
        let Declaration::Variable(var) = declaration else {
            continue;
        };
        let restarts = match variables.get(*var)?.section() {
            Section::Temporary => true,
            Section::Local | Section::Output => called,
            Section::Global
            | Section::Input
            | Section::InOut
            | Section::Instance
            | Section::Internal => false,
        };
        if restarts {
            restarting.push(named(lowering, *var)?);
        }
    }
    Some(restarting)
}

/// A declaration of the prologue, and the statements that store its
/// starting value.
struct Declared<'l> {
    name: Named,
    /// The type of what it declares, as its stores reach it, or its own type
    /// when nothing is stored into it, which the prologue still sets up
    /// (REQ-LOW-codegen-202).
    ty: Option<TypeId>,
    /// Whether it is a structure or an array this backend's layout gives no
    /// storage of its own in the body ([`unstored`]), whose slot is cleared
    /// instead of its fields or elements stored.
    cleared: bool,
    stores: Vec<&'l Stmt>,
}

fn emit(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    lowering: &Program,
) -> Result<(), Diagnostic> {
    let pou = super::current_pou(ctx).ok_or_else(Diagnostic::internal_error)?;
    for input in copied_in(lowering, ctx, pou).ok_or_else(Diagnostic::internal_error)? {
        emit_copy_in(emitter, ctx, lowering, &input)?;
    }
    for declared in planned(lowering, ctx)? {
        set_up(emitter, ctx, lowering, &declared)?;
        // Each run of stores at data offsets is emitted together, so that
        // the stores share the base offset they are reached from.
        let mut run = Vec::new();
        for stmt in declared.stores {
            match static_store(lowering, ctx, stmt) {
                Some(store) => run.push(store),
                None => {
                    emit_static_stores(emitter, ctx, lowering, &run)?;
                    run.clear();
                    super::stmt::emit_stmts(emitter, ctx, lowering, std::slice::from_ref(stmt))?;
                }
            }
        }
        emit_static_stores(emitter, ctx, lowering, &run)?;
    }
    Ok(())
}

/// Sets up the storage of `declared`: a structure's or an array's
/// data-region offset and the headers of the strings it holds, a string's
/// header, an instance's fields zeroed and the offsets it holds, and the
/// slot of an aggregate this layout keeps no storage for, cleared.
fn set_up(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    lowering: &Program,
    declared: &Declared,
) -> Result<(), Diagnostic> {
    if declared.cleared {
        let var_index = ctx.var_index(&declared.name)?;
        let zero = ctx.add_i32_constant(0);
        emitter.emit_load_const_i32(zero);
        emitter.emit_store_var_i32(var_index);
        return Ok(());
    }
    // An instance that starts from a template is copied from it
    // (`template.rs`).
    if super::template::emit_from_template(emitter, ctx, &declared.name)? {
        return Ok(());
    }
    // An instance with storage of its own, or an array of them, starts
    // again from zero, as the data region starts, then its setup stores the
    // offsets it holds.
    let instance = match (
        ctx.fb_instance(&declared.name),
        ctx.fb_array(&declared.name),
    ) {
        (Some(info), _) => Some((info.data_offset, info.slots)),
        (None, Some(array)) => Some((
            array.first.data_offset,
            array.slots().ok_or_else(Diagnostic::internal_error)?,
        )),
        (None, None) => None,
    };
    if let Some((data_offset, slots)) = instance {
        emit_zeroed(emitter, ctx, data_offset, slots)?;
        return crate::compile_setup::set_up_storage(
            emitter,
            ctx,
            lowering.types(),
            &declared.name,
        );
    }
    // A structure or an array is set up whether or not anything is stored
    // into it, so that its slot holds the offset of its own run.
    if super::aggregate::whole_region(ctx, &declared.name).is_some() {
        return crate::compile_setup::set_up_storage(
            emitter,
            ctx,
            lowering.types(),
            &declared.name,
        );
    }
    let Some(ty) = declared.ty else {
        return Ok(());
    };
    match lowering.types().kind(ty) {
        Some(TypeKind::String(_)) => {
            if let Some(info) = ctx.string_var(&declared.name) {
                emitter.emit_str_init(info.data_offset, info.max_length, info.char_width);
            }
        }
        Some(
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::Array { .. }
            | TypeKind::Structure { .. }
            | TypeKind::FunctionBlock { .. }
            | TypeKind::Program { .. }
            | TypeKind::Reference { .. },
        )
        | None => {}
    }
    Ok(())
}

/// Emits the stores of zero into the `slots` slots of the data region from
/// `data_offset` on, the fields of an instance and of those its fields hold:
/// `FB_STORE_PARAM` into each, from the base offsets [`zeroed_runs`] gives.
fn emit_zeroed(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    data_offset: u32,
    slots: u32,
) -> Result<(), Diagnostic> {
    let runs = zeroed_runs(data_offset, slots).ok_or_else(Diagnostic::internal_error)?;
    let zero = ctx.add_i32_constant(0);
    for (base, count) in runs {
        let base = ctx.add_i32_constant(base);
        emitter.emit_load_const_i32(base);
        let count = usize::try_from(count).map_err(|_| Diagnostic::internal_error())?;
        for index in (0..=FbFieldIndex::MAX).take(count) {
            emitter.emit_load_const_i32(zero);
            InstanceField::at(index).emit_store_keeping(emitter);
        }
        emitter.emit_pop();
    }
    Ok(())
}

/// The base offset and the number of slots after it of each run of the
/// `slots` slots from `data_offset` on, each as many slots as a field's
/// index, a byte, reaches from its base; `None` when an offset does not fit
/// a constant.
fn zeroed_runs(data_offset: u32, slots: u32) -> Option<Vec<(i32, u32)>> {
    let reach = u32::from(FbFieldIndex::MAX) + 1;
    let mut runs = Vec::new();
    let mut first = 0;
    while first < slots {
        let base = data_offset.checked_add(first.checked_mul(8)?)?;
        let count = (slots - first).min(reach);
        runs.push((i32::try_from(base).ok()?, count));
        first += count;
    }
    Some(runs)
}

/// The `VAR_INPUT`s of `pou` that this layout gives storage of their own,
/// a structure or an array, in declaration order: a call passes the data
/// offset of its argument in the input's slot, and the prologue copies the
/// argument in ([`emit_copy_in`]).
fn copied_in(lowering: &Program, ctx: &CompileContext, pou: PouId) -> Option<Vec<Named>> {
    let variables = lowering.variables();
    let mut inputs = Vec::new();
    for declaration in lowering.declarations(pou)? {
        let Declaration::Variable(var) = declaration else {
            continue;
        };
        if variables.get(*var)?.section() != Section::Input {
            continue;
        }
        let name = named(lowering, *var)?;
        if super::aggregate::whole_region(ctx, &name).is_some() {
            inputs.push(name);
        }
    }
    Some(inputs)
}

/// Copies the argument of the structure or array input `input` into the
/// input's own storage: the data offset the call left in the input's slot,
/// then the setup of the input's storage, which puts the offset of its own
/// run in the slot, then `COPY_REGION` into it. So the body works on a copy
/// and leaves the caller's variable as it was (REQ-LOW-codegen-165).
fn emit_copy_in(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    lowering: &Program,
    input: &Named,
) -> Result<(), Diagnostic> {
    let (var_index, desc_index) =
        super::aggregate::whole_region(ctx, input).ok_or_else(Diagnostic::internal_error)?;
    emitter.emit_load_var_i32(var_index);
    crate::compile_setup::set_up_storage(emitter, ctx, lowering.types(), input)?;
    emitter.emit_copy_region(var_index, desc_index, desc_index);
    Ok(())
}

/// The declarations of the prologue of the current body, in declaration
/// order, then the result, each with its stores; P9999 at a store this
/// backend does not emit yet.
fn planned<'l>(
    lowering: &'l Program,
    ctx: &CompileContext,
) -> Result<Vec<Declared<'l>>, Diagnostic> {
    let pou = super::current_pou(ctx).ok_or_else(Diagnostic::internal_error)?;
    let statements = lowering
        .prologue(pou)
        .ok_or_else(Diagnostic::internal_error)?;
    let restarting = restarting(lowering, pou).ok_or_else(Diagnostic::internal_error)?;
    if let Some(instance) = restarting
        .iter()
        .find(|name| is_instance(lowering, name) && ctx.fb_instance(name).is_none())
    {
        return Err(Diagnostic::not_implemented(Label::span(
            instance.span(),
            "Code generation does not support this function block instance yet",
        )));
    }
    let result = match lowering.result(pou) {
        Some(var) => Some(named(lowering, var).ok_or_else(Diagnostic::internal_error)?),
        None => None,
    };
    let mut planned: Vec<Declared> = restarting
        .into_iter()
        .chain(result)
        .map(|name| Declared {
            ty: own_type(lowering, &name),
            name,
            cleared: false,
            stores: Vec::new(),
        })
        .collect();
    for stmt in statements {
        let (place, empty) = match stmt.kind() {
            StmtKind::Assign { place, .. } => (place, false),
            StmtKind::AssignStr { place, value } => (
                place,
                matches!(value.kind(), StrExprKind::Literal(chars) if chars.is_empty()),
            ),
            StmtKind::AssignBits { .. }
            | StmtKind::Copy { .. }
            | StmtKind::FbCall { .. }
            | StmtKind::Call { .. }
            | StmtKind::If { .. }
            | StmtKind::Case { .. }
            | StmtKind::For { .. }
            | StmtKind::Loop { .. }
            | StmtKind::Exit(_)
            | StmtKind::Continue(_)
            | StmtKind::Return => return Err(super::unsupported_store(stmt)),
        };
        let unknown = || {
            Diagnostic::internal_error_at(Label::span(
                stmt.span().clone(),
                "A store of the prologue is into no variable the prologue declares",
            ))
        };
        let declared = planned
            .iter_mut()
            .find(|declared| declared.name.stored == Stored::Var(place.root()))
            .ok_or_else(unknown)?;
        let (ty, whole) = declared_type(lowering, place).ok_or_else(unknown)?;
        declared.ty = Some(ty);
        // The setup has just zeroed an instance with storage of its own, so
        // a store that leaves its storage cleared is left out, as `init`
        // leaves it out.
        let zeroed =
            ctx.fb_instance(&declared.name).is_some() || ctx.fb_array(&declared.name).is_some();
        if zeroed && clears(stmt) {
            continue;
        }
        // A store the instance's template holds is copied with it.
        if ctx.templates.holds(lowering, ctx, &declared.name, stmt) {
            continue;
        }
        // A store into an instance of the body's own, at the data offset
        // the layout gives the place (`static_place.rs`).
        if let Some(store) = static_store(lowering, ctx, stmt) {
            if !super::expr_can_emit(lowering, ctx, store.value()) {
                return Err(super::unsupported_store(stmt));
            }
            declared.stores.push(stmt);
            continue;
        }
        if unstored(lowering, ctx, place, &declared.name) {
            declared.cleared = true;
            continue;
        }
        if !super::can_emit(lowering, ctx, stmt) {
            return Err(super::unsupported_store(stmt));
        }
        // The setup of a whole string variable empties it.
        if !(empty && whole) {
            declared.stores.push(stmt);
        }
    }
    Ok(planned)
}

/// Whether `place`, a field or an element of the variable `name` of the
/// body, is in a structure, an array or an instance this backend's layout
/// keeps no storage of its own for inside a function, function block or
/// method body (REQ-LOW-codegen-165): the variable's slot holds what another
/// stores in it, so the prologue clears it rather than storing into what it
/// does not have.
fn unstored(lowering: &Program, ctx: &CompileContext, place: &Place, name: &Named) -> bool {
    if !matches!(
        place.path(),
        [Projection::Field(_) | Projection::Index(_), ..]
    ) {
        return false;
    }
    let Some(root) = lowering.variables().get(place.root()) else {
        return false;
    };
    let aggregate = matches!(
        lowering.types().kind(root.ty()),
        Some(TypeKind::Array { .. } | TypeKind::Structure { .. } | TypeKind::FunctionBlock { .. })
    );
    aggregate
        && ctx.fb_instance(name).is_none()
        && ctx.fb_array(name).is_none()
        && ctx.struct_var(name).is_none()
        && ctx.array_var(name).is_none()
        && ctx.struct_array_var(name).is_none()
}

/// Whether `name` is a function block instance, which starts again on
/// every call as it starts when the program is loaded. The prologue starts
/// again one this layout keeps storage for, but not one it keeps none for:
/// [`unstored`] would clear its slot and leave the instance's fields as the
/// last call left them, so the instance would keep its state.
fn is_instance(lowering: &Program, name: &Named) -> bool {
    let Stored::Var(var) = name.stored else {
        return false;
    };
    lowering.variables().get(var).is_some_and(|variable| {
        matches!(
            lowering.types().kind(variable.ty()),
            Some(TypeKind::FunctionBlock { .. })
        )
    })
}

/// Whether `stmt` stores the value that leaves storage cleared: the cleared
/// value, or an empty string, whose header the setup has just written.
fn clears(stmt: &Stmt) -> bool {
    match stmt.kind() {
        StmtKind::Assign { value, .. } => super::init::is_cleared(value),
        StmtKind::AssignStr { value, .. } => {
            matches!(value.kind(), StrExprKind::Literal(chars) if chars.is_empty())
        }
        StmtKind::AssignBits { .. }
        | StmtKind::Copy { .. }
        | StmtKind::FbCall { .. }
        | StmtKind::Call { .. }
        | StmtKind::If { .. }
        | StmtKind::Case { .. }
        | StmtKind::For { .. }
        | StmtKind::Loop { .. }
        | StmtKind::Exit(_)
        | StmtKind::Continue(_)
        | StmtKind::Return => false,
    }
}

/// The type the variable `name` is declared with; `None` for a field.
fn own_type(lowering: &Program, name: &Named) -> Option<TypeId> {
    match name.stored {
        Stored::Var(var) => Some(lowering.variables().get(var)?.ty()),
        Stored::Field(..) => None,
    }
}

/// The type of the variable `place` stores into, through the reference that
/// holds it for an output or a result passed by reference, and whether
/// `place` is that whole variable.
fn declared_type(lowering: &Program, place: &Place) -> Option<(TypeId, bool)> {
    let ty = lowering.variables().get(place.root())?.ty();
    match place.path() {
        [] => Some((ty, true)),
        [Projection::Deref, rest @ ..] => {
            let (target, _) = lowering.types().reference(ty)?;
            Some((target, rest.is_empty()))
        }
        [Projection::Field(_) | Projection::Index(_), ..] => Some((ty, false)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeroed_runs_when_no_slots_then_no_runs() {
        assert_eq!(zeroed_runs(64, 0), Some(vec![]));
    }

    #[test]
    fn zeroed_runs_when_slots_within_field_index_then_one_run() {
        assert_eq!(zeroed_runs(64, 6), Some(vec![(64, 6)]));
    }

    #[test]
    fn zeroed_runs_when_more_slots_than_field_index_reaches_then_next_run_from_next_base() {
        assert_eq!(
            zeroed_runs(64, 300),
            Some(vec![(64, 256), (64 + 256 * 8, 44)])
        );
    }

    #[test]
    fn zeroed_runs_when_base_beyond_constant_then_none() {
        assert_eq!(zeroed_runs(u32::MAX - 8, 300), None);
    }
}
