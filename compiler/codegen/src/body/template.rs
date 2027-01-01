//! A template of the initial state of a function block instance that starts
//! again on every call (ADR-0076).
//!
//! An instance a function or method declares in `VAR` or `VAR_TEMP`, or a
//! function block or program declares in `VAR_TEMP`, starts each call in its
//! initial state (REQ-LOW-codegen-202). Storing each of its starting values
//! at the head of every call takes code in proportion to the instance:
//! thousands of stores for a block that holds tables, repeated in every POU
//! that declares one, which can pass the size a function may take.
//!
//! Instead, before any body is compiled, the instances whose starting values
//! are all constants that its run reaches at a data offset
//! (`static_place.rs`) are grouped by their block and those values, and each
//! group has one template: a run of the data region laid out as the
//! instance's run is, and a function that `init` calls once to give it the
//! headers of its strings and those starting values. At the head of every
//! call, the prologue copies the template over the instance's run with
//! `COPY_REGION` and stores the offsets of what the instance's fields hold
//! again, which the copy left pointing into the template. A starting value
//! the template does not hold is stored after the copy, as before.
//!
//! The copy takes the whole run, so it is used only when the run is a whole
//! number of slots, which `COPY_REGION`'s descriptor sizes.

use std::collections::HashMap;

use ironplc_container::{FieldType, FunctionId};
use ironplc_ir::lowered::{Const, Program, Stmt, StmtKind};
use ironplc_ir::Diagnostic;

use super::prologue::restarting;
use super::static_place::{emit_static_stores, static_store, StaticStore};
use crate::access::{Named, Stored};
use crate::compile::{finalize_function, CompileContext, FinalizedFunction, StringVarInfo};
use crate::emit::Emitter;
use crate::held_instances::{emit_held_offsets, headers_shifted, DataOffset};
use crate::layout::run_slots;

/// The templates of a program, and the instances that start from each.
#[derive(Default)]
pub(crate) struct Templates<'p> {
    templates: Vec<Template<'p>>,
    /// The template each instance starts from, by the instance.
    uses: HashMap<Stored, usize>,
}

/// One template: its run, the descriptor that sizes it, and what its
/// function stores into it.
struct Template<'p> {
    function_id: FunctionId,
    start: DataOffset,
    desc_index: u16,
    headers: Vec<StringVarInfo>,
    stores: Vec<StaticStore<'p>>,
}

/// What a template is the template of: a block, its run's size, and each
/// constant starting value at its offset from the start of the run, as
/// bits.
type Key = (u16, u32, Vec<(u32, u64, u8)>);

impl<'p> Templates<'p> {
    /// Whether the instance `name` starts from a template, and `stmt`, a
    /// store of the prologue into it, is one the template holds, which the
    /// prologue leaves out.
    pub(super) fn holds(
        &self,
        lowering: &Program,
        ctx: &CompileContext,
        name: &Named,
        stmt: &Stmt,
    ) -> bool {
        self.uses.contains_key(&name.stored) && held_store(lowering, ctx, stmt).is_some()
    }

    /// The template the instance `name` starts from: its run's offset and
    /// the descriptor that sizes it.
    pub(super) fn of(&self, name: &Named) -> Option<(DataOffset, u16)> {
        let template = self.templates.get(*self.uses.get(&name.stored)?)?;
        Some((template.start, template.desc_index))
    }
}

/// A store of the prologue that a template holds: a constant starting value
/// that does not leave storage cleared, into a place its instance's run
/// reaches at a data offset.
fn held_store<'s>(
    lowering: &Program,
    ctx: &CompileContext,
    stmt: &'s Stmt,
) -> Option<StaticStore<'s>> {
    let StmtKind::Assign { value, .. } = stmt.kind() else {
        return None;
    };
    if super::constant(value).is_none() || super::init::is_cleared(value) {
        return None;
    }
    static_store(lowering, ctx, stmt)
}

/// The bits of `value`, with a tag for its kind, as a template's key holds
/// it.
fn const_bits(value: Const) -> (u64, u8) {
    match value {
        Const::Bool(value) => (u64::from(value), 0),
        Const::I32(value) => (u64::from(value as u32), 1),
        Const::I64(value) => (value as u64, 2),
        Const::F32(value) => (u64::from(value.to_bits()), 3),
        Const::F64(value) => (value.to_bits(), 4),
    }
}

/// Plans the templates of every instance that starts again on every call,
/// and installs them in `ctx`: reserves each template's run after the data
/// region laid out so far, a descriptor that sizes it from
/// `add_descriptor`, and its function's id from `next_function_id` on, in
/// order.
pub(crate) fn plan(
    ctx: &mut CompileContext<'_>,
    mut add_descriptor: impl FnMut(u8, u32) -> u16,
    mut next_function_id: u16,
) -> Result<(), Diagnostic> {
    let lowering = ctx.lowering()?;
    let mut templates: Vec<Template> = Vec::new();
    let mut uses = HashMap::new();
    let mut by_key: HashMap<Key, usize> = HashMap::new();
    for pou in lowering.pous().ids() {
        let (Some(names), Some(prologue)) = (restarting(lowering, pou), lowering.prologue(pou))
        else {
            continue;
        };
        for name in names {
            let Stored::Var(var) = name.stored else {
                continue;
            };
            let Some(instance) = ctx.fb_instance(&name) else {
                continue;
            };
            if instance.bytes == 0 || instance.bytes % 8 != 0 {
                continue;
            }
            let (start, bytes, type_id) = (instance.data_offset, instance.bytes, instance.type_id);
            let held = instance.held.clone();
            let stores: Vec<StaticStore> = prologue
                .iter()
                .filter(|stmt| stores_into(stmt, var))
                .filter_map(|stmt| held_store(lowering, ctx, stmt))
                .collect();
            let mut key_stores = Vec::with_capacity(stores.len());
            for store in &stores {
                let value =
                    super::constant(store.value()).ok_or_else(Diagnostic::internal_error)?;
                let (bits, tag) = const_bits(value);
                let relative = store.offset().checked_sub(start);
                key_stores.push((relative.ok_or_else(Diagnostic::internal_error)?, bits, tag));
            }
            let key = (type_id.raw(), bytes, key_stores);
            let index = match by_key.get(&key) {
                Some(index) => *index,
                None => {
                    let at = ctx.data_region_offset;
                    ctx.data_region_offset = at
                        .checked_add(bytes)
                        .ok_or_else(Diagnostic::internal_error)?;
                    let shift = at
                        .checked_sub(start)
                        .ok_or_else(Diagnostic::internal_error)?;
                    let headers =
                        headers_shifted(&held, shift).ok_or_else(Diagnostic::internal_error)?;
                    let stores = stores
                        .iter()
                        .map(|store| store.shifted(shift))
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(Diagnostic::internal_error)?;
                    templates.push(Template {
                        function_id: FunctionId::new(next_function_id),
                        start: at,
                        desc_index: add_descriptor(FieldType::I64 as u8, run_slots(bytes)),
                        headers,
                        stores,
                    });
                    next_function_id = next_function_id
                        .checked_add(1)
                        .ok_or_else(Diagnostic::internal_error)?;
                    by_key.insert(key, templates.len() - 1);
                    templates.len() - 1
                }
            };
            uses.insert(name.stored, index);
        }
    }
    ctx.templates = Templates { templates, uses };
    Ok(())
}

/// Whether `stmt` stores into the variable `var` or a place inside it.
fn stores_into(stmt: &Stmt, var: ironplc_ir::lowered::VarId) -> bool {
    matches!(stmt.kind(), StmtKind::Assign { place, .. } if place.root() == var)
}

/// Emits the prologue's setup of the instance `name` from its template:
/// the offset of its run in its slot, the template copied over the run, and
/// the offsets of what its fields hold stored again. `false` when the
/// instance starts from no template.
pub(super) fn emit_from_template(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    name: &Named,
) -> Result<bool, Diagnostic> {
    let Some((template, desc_index)) = ctx.templates.of(name) else {
        return Ok(false);
    };
    let instance = ctx
        .fb_instance(name)
        .ok_or_else(Diagnostic::internal_error)?;
    let (start, var_index, held) = (
        instance.data_offset,
        instance.var_index,
        instance.held.clone(),
    );
    let start = i32::try_from(start).map_err(|_| Diagnostic::internal_error())?;
    let template = i32::try_from(template).map_err(|_| Diagnostic::internal_error())?;
    let start = ctx.add_i32_constant(start);
    emitter.emit_load_const_i32(start);
    emitter.emit_store_var_i32(var_index);
    let template = ctx.add_i32_constant(template);
    emitter.emit_load_const_i32(template);
    emitter.emit_copy_region(var_index, desc_index, desc_index);
    emit_held_offsets(emitter, ctx, &held);
    Ok(true)
}

/// Compiles the function of each template, in order of their ids: the
/// headers of the template's strings, then its starting values.
pub(crate) fn compile_functions(
    ctx: &mut CompileContext,
) -> Result<Vec<(FunctionId, FinalizedFunction)>, Diagnostic> {
    let lowering = ctx.lowering()?;
    let templates = std::mem::take(&mut ctx.templates);
    let mut compiled = Vec::with_capacity(templates.templates.len());
    for template in &templates.templates {
        let mut emitter = Emitter::new();
        for header in &template.headers {
            emitter.emit_str_init(header.data_offset, header.max_length, header.char_width);
        }
        emit_static_stores(&mut emitter, ctx, lowering, &template.stores)?;
        emitter.emit_ret_void();
        compiled.push((template.function_id, finalize_function(&mut emitter, ctx)?));
    }
    ctx.templates = templates;
    Ok(compiled)
}
