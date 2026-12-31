//! Emits a lowered `Copy`: a whole array or structure assigned from another,
//! and an instance stored in a field of another instance.
//!
//! An aggregate variable's slot holds the byte offset of its data region,
//! and `COPY_REGION` moves the bytes from the region whose offset is on the
//! stack to the region of the destination, sizing both from their array
//! descriptors. The backend emits a `Copy` between whole variables, and
//! fields of the current instance, that this backend's layout keeps as
//! aggregate regions, an array of structures included, which is copied by
//! value (REQ-LOW-codegen-165).
//!
//! A structure or array field of such a structure, `r.tl`, is a run of the
//! structure's own region, at a fixed offset in it, so it is a region too:
//! a copy pushes its offset, the structure's plus the field's, and copies
//! into it through the structure's scratch slot, which first takes that
//! offset, since `COPY_REGION` names its destination by a slot. It is sized
//! by the descriptor the structure's declaration registers for the field
//! (REQ-LOW-codegen-204).
//!
//! An element of an array of structures, `ps[i]`, a structure or array field
//! of one, `ps[i].tl`, and an inner array of an array of arrays, `rows[i]`,
//! are regions the same way, at the position the subscripts give, and so is
//! any of them reached through another, `recs[i].m[j]` and `qs[i].ps[j]`:
//! the layout keeps each in the region of the variable that holds the
//! outermost array (`compile_element_region.rs`). Its offset is computed
//! from the subscripts of each array, each first checked to lie in its
//! array, as an `Index` is checked (REQ-LOW-codegen-099), and a copy into it
//! goes through the scratch slot of that variable (REQ-LOW-codegen-205,
//! REQ-LOW-codegen-216, REQ-LOW-codegen-218). An inner array of STRING is
//! the run of the strings its subscripts select.
//!
//! A `Copy` to what a reference variable refers to, `p^ := z`, copies `z`
//! into it with `COPY_REGION_DEREF`, through the reference, sized by the
//! descriptor `p`'s declaration registers (REQ-LOW-codegen-193).
//!
//! A structure or array field of another function block instance this
//! backend calls as a variable, `f.p`, is a region too when the instance
//! keeps a run of the data region for it (`held_instances.rs`): its offset
//! is the one the field's slot holds, which `FB_LOAD_PARAM` pushes, and a
//! copy into it stores that offset in the scope's region scratch slot first,
//! since `COPY_REGION` names its destination by a slot. It is sized by the
//! descriptor the block's layout registers for the field
//! (REQ-LOW-codegen-220). The field of the instance a function block's body
//! or method works on, `p`, is a whole variable of that body: its copy slot
//! holds the run's offset.
//!
//! A structure or array field of another instance that has no run of its own,
//! one that holds a string, has no region in this layout. For a `Copy` to one
//! (`place::instance_slot`), the backend stores the region offset of the
//! value in the field's slot, as it stores a call's input (`fb_call.rs`): the
//! source's offset, or the offset the source's slot holds when the source is
//! such a field too. This backend compiles no read of what such a field
//! holds, in the block's body, a method or a caller, and makes no reference
//! to one (`whole_referable`), so no program tells the offset from a copy.
//!
//! A `Copy` of a whole instance to another is `instance_copy.rs`'s, into a
//! field that holds one too. An instance it does not copy, one it does not
//! reach or of a block the layout keeps no instance of, is stored in such a
//! field by its slot: the field's slot takes the instance's slot, which holds
//! the data offset of its fields. Every other `Copy` is not supported yet
//! (P9999).

use ironplc_container::VarIndex;
use ironplc_ir::lowered::Program;
use ironplc_ir::lowered::{Place as LoweredPlace, TypeKind};
use ironplc_ir::SourceSpan;
use ironplc_ir::{Diagnostic, Label};

use super::place::{
    instance_region, instance_slot, referenced_by, struct_element, struct_field, variable_name,
    LoweredSubscript,
};
use super::{stored, subscripts_can_emit};
use crate::access::Named;
use crate::compile::{CompileContext, DEFAULT_OP_TYPE};
use crate::compile_element_region::ElementRegion;
use crate::compile_expr::emit_load_var;
use crate::emit::Emitter;
use crate::field_access::FieldOf;
use crate::layout::instance_array_shape;

/// Where an aggregate's data region is found, and the descriptor that sizes
/// it.
struct Region<'l> {
    start: Start<'l>,
    desc_index: u16,
}

/// Where the first byte of a [`Region`] is.
enum Start<'l> {
    /// At the data offset the slot holds: a whole variable.
    Slot(VarIndex),
    /// `byte_offset` bytes past the data offset the slot `structure` holds:
    /// a field of that structure. `COPY_REGION` names the destination by a
    /// slot that holds its data offset, so a copy into the field first
    /// stores the field's offset in `scratch`, the structure's scratch slot.
    Field {
        structure: VarIndex,
        byte_offset: i32,
        scratch: VarIndex,
    },
    /// At the position the subscripts of one or more arrays give, in the
    /// region of the variable that holds them. A copy into it stores its
    /// offset in the scratch slot of that variable, as for a field.
    Element(ElementRegion<LoweredSubscript<'l>>),
    /// At the data offset the field `field` of another instance holds,
    /// `f.p`. A copy into it stores that offset in `scratch`, the scope's
    /// region scratch slot.
    InstanceField {
        field: FieldOf<LoweredSubscript<'l>>,
        scratch: VarIndex,
    },
}

impl Region<'_> {
    /// Pushes the data offset of the region. An aggregate value has no
    /// operation type, so its slot is loaded at the default slot type; a
    /// field's offset is the 32-bit sum of the structure's and the field's
    /// own within it.
    fn emit_offset(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        match &self.start {
            Start::Slot(var_index) => emit_load_var(emitter, *var_index, DEFAULT_OP_TYPE),
            Start::Field {
                structure,
                byte_offset,
                ..
            } => {
                emitter.emit_load_var_i32(*structure);
                let offset = ctx.add_i32_constant(*byte_offset);
                emitter.emit_load_const_i32(offset);
                emitter.emit_add_i32();
            }
            Start::Element(element) => element.emit_offset(emitter, ctx)?,
            Start::InstanceField { field, .. } => field.emit_held(emitter, ctx)?,
        }
        Ok(())
    }

    /// Emits the copy into the region of the structure or array whose
    /// region's offset is on the stack, sized by the descriptor `src_desc`:
    /// `COPY_REGION`, through the scratch slot for a field or an element.
    fn emit_copy_into(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
        src_desc: u16,
    ) -> Result<(), Diagnostic> {
        let slot = match &self.start {
            Start::Slot(var_index) => *var_index,
            Start::Field { scratch, .. } => {
                self.emit_offset(emitter, ctx)?;
                emitter.emit_store_var_i32(*scratch);
                *scratch
            }
            Start::Element(element) => {
                self.emit_offset(emitter, ctx)?;
                emitter.emit_store_var_i64(element.scratch_var_index);
                element.scratch_var_index
            }
            Start::InstanceField { scratch, .. } => {
                self.emit_offset(emitter, ctx)?;
                emitter.emit_store_var_i32(*scratch);
                *scratch
            }
        };
        emitter.emit_copy_region(slot, self.desc_index, src_desc);
        Ok(())
    }
}

/// The aggregate the reference in `ref_slot` refers to, and the descriptor
/// that sizes it.
struct Referenced {
    ref_slot: VarIndex,
    desc_index: u16,
}

/// Whether this backend emits the copy of `src` to `dst`.
pub(super) fn can_emit(
    lowering: &Program,
    ctx: &CompileContext,
    dst: &LoweredPlace,
    src: &LoweredPlace,
) -> bool {
    let from_region = region(lowering, ctx, src).is_some();
    if region(lowering, ctx, dst).is_some() || referenced(lowering, ctx, dst).is_some() {
        return from_region;
    }
    instance_slot(lowering, ctx, dst).is_some()
        && (from_region
            || instance_slot(lowering, ctx, src).is_some()
            || instance(lowering, ctx, src).is_some())
}

/// Emits the copy of `src` to `dst`: the source's data offset, then
/// `COPY_REGION` into the destination, `COPY_REGION_DEREF` into what a
/// reference refers to, or `FB_STORE_PARAM` into the field of an instance.
pub(super) fn emit_copy(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    lowering: &Program,
    dst: &LoweredPlace,
    src: &LoweredPlace,
    span: &SourceSpan,
) -> Result<(), Diagnostic> {
    if region(lowering, ctx, dst).is_none() {
        if let Some(field) = instance_slot(lowering, ctx, dst) {
            return field.emit_assign_fitting(emitter, ctx, |emitter, ctx| {
                emit_source(emitter, ctx, lowering, src, span)
            });
        }
    }
    if let Some(dst) = referenced(lowering, ctx, dst) {
        let src = region(lowering, ctx, src).ok_or_else(|| no_region(span))?;
        src.emit_offset(emitter, ctx)?;
        emitter.emit_copy_region_deref(dst.ref_slot, dst.desc_index, src.desc_index);
        return Ok(());
    }
    let src = region(lowering, ctx, src).ok_or_else(|| no_region(span))?;
    src.emit_offset(emitter, ctx)?;
    emit_copy_from_stack(emitter, ctx, lowering, dst, src.desc_index, span)
}

/// Whether this backend copies a structure or an array into `dst`: a whole
/// variable or a field of the current instance that it keeps as a region,
/// or a structure or array field of such a structure.
pub(super) fn reaches_region(lowering: &Program, ctx: &CompileContext, dst: &LoweredPlace) -> bool {
    region(lowering, ctx, dst).is_some()
}

/// Whether this backend passes `src` as the structure, array or function
/// block input of a function or method: a place it keeps as a region, a
/// structure or array field of another instance among them, or an instance
/// it calls as a variable, or a field of one that holds an instance, whose
/// slot holds the data offset of its fields.
///
/// A structure or array field of another instance that has no run of its
/// own holds only the offset of what was last stored in it, which the
/// callee's prologue would copy in, so it is not passed (P9999).
pub(super) fn reaches_argument(
    lowering: &Program,
    ctx: &CompileContext,
    src: &LoweredPlace,
) -> bool {
    let holds_instance = matches!(
        lowering.types().kind(src.ty()),
        Some(TypeKind::FunctionBlock { .. })
    );
    region(lowering, ctx, src).is_some()
        || instance(lowering, ctx, src).is_some()
        || (holds_instance && instance_slot(lowering, ctx, src).is_some())
}

/// Emits the copy into `dst` of the structure or array whose region's offset
/// is on the stack, sized by the descriptor `src_desc`: `COPY_REGION`.
pub(super) fn emit_copy_from_stack(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    lowering: &Program,
    dst: &LoweredPlace,
    src_desc: u16,
    span: &SourceSpan,
) -> Result<(), Diagnostic> {
    let dst = region(lowering, ctx, dst).ok_or_else(|| no_region(span))?;
    dst.emit_copy_into(emitter, ctx, src_desc)
}

/// Pushes the data offset of `src`, the source of a copy into a field of an
/// instance: the offset of its region, the offset its slot holds when it is
/// an instance, or the one the slot of the instance's field it is holds.
///
/// It is also what a call passes for a structure or array input of a
/// function or method (`call_args.rs`), which so takes the caller's region
/// rather than a copy of it. This backend compiles no read of such an input
/// in the callee's body, so no program tells the two apart.
pub(super) fn emit_source(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    lowering: &Program,
    src: &LoweredPlace,
    span: &SourceSpan,
) -> Result<(), Diagnostic> {
    if let Some(region) = region(lowering, ctx, src) {
        return region.emit_offset(emitter, ctx);
    }
    if let Some(var_index) = instance(lowering, ctx, src) {
        emit_load_var(emitter, var_index, DEFAULT_OP_TYPE);
        return Ok(());
    }
    instance_slot(lowering, ctx, src)
        .ok_or_else(|| no_region(span))?
        .emit_load(emitter, ctx)
}

/// The internal error for a copy `can_emit` should have rejected.
pub(super) fn no_region(span: &SourceSpan) -> Diagnostic {
    Diagnostic::internal_error_at(Label::span(
        span.clone(),
        "A lowered copy has no data region",
    ))
}

/// The slot of `place`, when it is a function block instance this backend
/// calls as a variable (`fb_call.rs`).
fn instance(lowering: &Program, ctx: &CompileContext, place: &LoweredPlace) -> Option<VarIndex> {
    if !matches!(
        lowering.types().kind(place.ty()),
        Some(TypeKind::FunctionBlock { .. })
    ) {
        return None;
    }
    let name = variable_name(lowering, ctx, place)?;
    ctx.fb_instance(&name).map(|info| info.var_index)
}

/// Whether this backend keeps a data region for `place`.
pub(super) fn has_region(lowering: &Program, ctx: &CompileContext, place: &LoweredPlace) -> bool {
    region(lowering, ctx, place).is_some()
}

/// The data region of `place`, when it is a whole variable or a field of the
/// current instance that this backend keeps as a structure, an array, or an
/// array of structures; a structure or array field of such a structure; a
/// structure or array such a variable holds at a position subscripts give;
/// or a structure or array field of another instance, in a run of its own.
/// A `REF_TO ARRAY` parameter's slot holds a variable index, not a region,
/// so it has none.
fn region<'l>(
    lowering: &'l Program,
    ctx: &CompileContext,
    place: &'l LoweredPlace,
) -> Option<Region<'l>> {
    // A whole variable, or what a function's or method's structure result
    // refers to, `MK^`, which is the structure the body writes.
    let whole = stored(lowering, ctx, place).or_else(|| variable_name(lowering, ctx, place));
    let Some(name) = whole else {
        return field_region(lowering, ctx, place)
            .or_else(|| element_region(lowering, ctx, place))
            .or_else(|| instance_field_region(lowering, ctx, place));
    };
    let (var_index, desc_index) = whole_region(ctx, &name)?;
    Some(Region {
        start: Start::Slot(var_index),
        desc_index,
    })
}

/// The slot of the variable `name`, whose data region holds the whole of
/// it, and the descriptor that sizes it, when this backend keeps it as a
/// structure, an array, or an array of structures. A `REF_TO ARRAY`
/// parameter's slot holds a variable index, not a region, so it has none.
pub(super) fn whole_region(ctx: &CompileContext, name: &Named) -> Option<(VarIndex, u16)> {
    if let Some(info) = ctx.struct_var(name) {
        return Some((info.var_index, info.desc_index));
    }
    // An array of structures: its descriptor covers the whole array, string
    // fields included, so `COPY_REGION` copies it by value, and the target
    // is no alias of the source.
    if let Some(info) = ctx.struct_array_var(name) {
        return Some((info.var_index, info.desc_index));
    }
    let info = ctx.array_var(name).filter(|info| !info.is_ref)?;
    Some((info.var_index, info.desc_index))
}

/// Whether a reference to `place`, the whole of the variable `name`, names
/// the variable: any variable but a structure or an array of values this
/// backend keeps no data region for.
///
/// A reference to a structure or an array names the variable's slot, and an
/// access through the reference reads and writes the region whose offset
/// the slot holds. A structure or array field of the current instance that
/// has no run of its own, one that holds a string, has no region in this
/// layout: its slot holds zero, or the offset of the value a call stored
/// for an input (`fb_call.rs`), so an access through a reference to it
/// would read and write another variable. This backend makes no reference
/// to one (P9999), as it compiles no other use of what such a field holds
/// (REQ-LOW-codegen-240).
///
/// An array of instances is reached as its elements are
/// (`instance_arrays.rs`), and this backend follows no reference to one, so
/// a reference to one names its slot whether it has a run or not.
pub(super) fn whole_referable(
    lowering: &Program,
    ctx: &CompileContext,
    place: &LoweredPlace,
    name: &Named,
) -> bool {
    let types = lowering.types();
    let values = matches!(
        types.kind(place.ty()),
        Some(TypeKind::Structure { .. } | TypeKind::Array { .. })
    ) && instance_array_shape(types, place.ty()).is_none();
    // A function's `VAR_IN_OUT` parameter passes on the reference its
    // caller made.
    !values || ctx.in_out_ref_slot(name).is_some() || whole_region(ctx, name).is_some()
}

/// The data region of `place`, when it is a structure or array field, to any
/// depth of structure fields, of a structure this backend keeps as a region:
/// `r.tl`. A structure's fields are laid out in its own region, so the
/// field's region is the run of it the field takes, sized by the descriptor
/// the structure's declaration registers for the field. A field of an
/// element of an array, `ps[i].tl`, is [`element_region`]'s.
fn field_region<'l>(
    lowering: &Program,
    ctx: &CompileContext,
    place: &LoweredPlace,
) -> Option<Region<'l>> {
    let (structure, slot, ty) = struct_field(lowering, ctx, place)?;
    let info = ctx.struct_var(&structure)?;
    let desc_index = *info.regions.get(&ty)?;
    Some(Region {
        start: Start::Field {
            structure: info.var_index,
            byte_offset: i32::try_from(slot.raw().checked_mul(8)?).ok()?,
            scratch: info.scratch_var_index?,
        },
        desc_index,
    })
}

/// The data region of `place`, when it is a structure or array that this
/// backend keeps in the region of a structure, an array of structures or an
/// array of arrays, at a position the subscripts of one or more arrays give:
/// `ps[i]`, `ps[i].tl`, `r.ps[i]`, `rows[i]` and `recs[i].m[j]`. It is a run
/// of that region, sized by the descriptor the variable's declaration
/// registers for its type. A place with a subscript this backend does not
/// emit has none.
fn element_region<'l>(
    lowering: &'l Program,
    ctx: &CompileContext,
    place: &'l LoweredPlace,
) -> Option<Region<'l>> {
    if !subscripts_can_emit(lowering, ctx, place) {
        return None;
    }
    let element = struct_element(lowering, ctx, place)?;
    Some(Region {
        desc_index: element.desc_index,
        start: Start::Element(element),
    })
}

/// The data region of `place`, when it is a structure or array field of
/// another instance that this backend calls as a variable, `f.p`, in a run
/// of the data region of its own, and the scope has the region scratch
/// slot a copy into it takes.
fn instance_field_region<'l>(
    lowering: &'l Program,
    ctx: &CompileContext,
    place: &'l LoweredPlace,
) -> Option<Region<'l>> {
    let (field, desc_index) = instance_region(lowering, ctx, place)?;
    Some(Region {
        start: Start::InstanceField {
            field,
            scratch: ctx.region_scratch()?,
        },
        desc_index,
    })
}

/// What `place` is, when it is the array or structure a reference variable
/// refers to, `p^`, whose declaration registered the descriptor that sizes
/// it.
fn referenced(
    lowering: &Program,
    ctx: &CompileContext,
    place: &LoweredPlace,
) -> Option<Referenced> {
    let name = referenced_by(lowering, ctx, place)?;
    Some(Referenced {
        ref_slot: ctx.var_index(&name).ok()?,
        desc_index: ctx.region_ref(&name)?,
    })
}
