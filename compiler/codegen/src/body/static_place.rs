//! A store of a body's prologue into a function block instance of its own,
//! at the data offset the layout gives the place when it compiles.
//!
//! An instance a function or method declares in `VAR` or `VAR_TEMP`, and
//! one a function block or program declares in `VAR_TEMP`, has a run of the
//! data region of its own, which is static (ADR-0068): its fields, then the
//! runs of the instances, structures and arrays they hold
//! (`held_instances.rs`). So every field of it, every field of an instance
//! it holds, to any depth, and every field or element of a structure or
//! array field of one, at constant subscripts, is at a data offset known
//! when the prologue compiles. The prologue stores a starting value there
//! with `FB_STORE_PARAM` at that offset, as it zeroes the instance.
//!
//! A body other than the instance's own reaches the instances it holds only
//! through the copy slots of their holders' blocks, which belong to those
//! blocks' frames: the VM lets a body address its own frame's slots and no
//! other's. The offset reaches them without a slot.
//!
//! An element and a field of a structure take one 8-byte slot each, as
//! `STORE_ARRAY` and `FB_STORE_PARAM` store them. A place in or after a
//! string is not reached this way, since a string's run is not a whole
//! number of slots.

use ironplc_ir::lowered::Program;
use ironplc_ir::lowered::{
    ArrayIndex, Const, Expr, Place, Projection, Stmt, StmtKind, TypeId, TypeKind, TypeTable,
};
use ironplc_ir::Diagnostic;

use super::expr::emit_expr;
use super::{constant, stored_field, stored_variable};
use crate::compile::{CompileContext, FbFieldIndex};
use crate::emit::Emitter;
use crate::held_instances::{block_of, held_at, layout_of_type, DataOffset};
use crate::layout::slots;

/// A store of a starting value at a data offset: the offset, and the value.
pub(super) struct StaticStore<'s> {
    offset: DataOffset,
    value: &'s Expr,
}

impl<'s> StaticStore<'s> {
    /// The value stored.
    pub(super) fn value(&self) -> &'s Expr {
        self.value
    }

    /// The data offset stored at.
    pub(super) fn offset(&self) -> DataOffset {
        self.offset
    }

    /// The same store, `shift` bytes later in the data region; `None` when
    /// the offset overflows.
    pub(super) fn shifted(&self, shift: u32) -> Option<Self> {
        Some(Self {
            offset: self.offset.checked_add(shift)?,
            value: self.value,
        })
    }
}

/// The store `stmt` is, when it stores a value into a place inside a
/// function block instance with a run of its own, at a data offset the
/// layout gives it. `None` for any other statement.
pub(super) fn static_store<'s>(
    lowering: &Program,
    ctx: &CompileContext,
    stmt: &'s Stmt,
) -> Option<StaticStore<'s>> {
    let StmtKind::Assign { place, value } = stmt.kind() else {
        return None;
    };
    Some(StaticStore {
        offset: offset(lowering, ctx, place)?,
        value,
    })
}

/// Emits `stores`, a run of stores into one instance: each pushes its value
/// and stores it with `FB_STORE_PARAM` at its slot from a base offset,
/// which is pushed once for the stores after it that its field index
/// reaches, and popped after them.
pub(super) fn emit_static_stores(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    lowering: &Program,
    stores: &[StaticStore<'_>],
) -> Result<(), Diagnostic> {
    let mut base: Option<DataOffset> = None;
    for store in stores {
        let reached = base.and_then(|base| field_index(base, store.offset));
        let index = match reached {
            Some(index) => index,
            None => {
                if base.is_some() {
                    emitter.emit_pop();
                }
                let offset =
                    i32::try_from(store.offset).map_err(|_| Diagnostic::internal_error())?;
                let offset = ctx.add_i32_constant(offset);
                emitter.emit_load_const_i32(offset);
                base = Some(store.offset);
                0
            }
        };
        emit_expr(emitter, ctx, lowering, store.value)?;
        emitter.emit_fb_store_param(index);
    }
    if base.is_some() {
        emitter.emit_pop();
    }
    Ok(())
}

/// The field index `FB_STORE_PARAM` stores at `offset` with from `base`:
/// `None` when `offset` is not a whole number of slots from `base` that the
/// index reaches.
fn field_index(base: DataOffset, offset: DataOffset) -> Option<FbFieldIndex> {
    let distance = offset.checked_sub(base)?;
    if distance % 8 != 0 {
        return None;
    }
    FbFieldIndex::try_from(distance / 8).ok()
}

/// The data offset of the scalar `place`, inside the instance its root
/// variable is, which has a run of its own: through the instances its
/// fields hold, then the structure or array field that ends that run, if
/// any. `None` for any other place.
fn offset(lowering: &Program, ctx: &CompileContext, place: &Place) -> Option<DataOffset> {
    let types = lowering.types();
    let name = stored_variable(lowering, ctx, place.root())?;
    let instance = ctx.fb_instance(&name)?;
    let held = &instance.held;
    let (mut offset, mut type_id) = (instance.data_offset, instance.type_id);
    let mut indices = &instance.field_indices;
    let mut ty = lowering.variables().get(place.root())?.ty();
    let mut path = place.path();
    while let [Projection::Field(field), rest @ ..] = path {
        let index = *indices.get(field)?;
        let field_ty = types.fields(ty)?.get(field.index() as usize)?.ty;
        let block = layout_of_type(ctx, type_id)?;
        if block.held.iter().any(|held| held.field == *field) {
            let nested = block_of(ctx, &stored_field(lowering, ctx, ty, *field)?)?;
            offset = held_at(held, offset, index)?;
            (type_id, indices, ty, path) = (nested.type_id, nested.field_indices, field_ty, rest);
            continue;
        }
        if block
            .regions
            .iter()
            .any(|region| region.field == *field && !region.string)
        {
            return within(types, held_at(held, offset, index)?, field_ty, rest);
        }
        let slot = offset.checked_add(u32::from(index).checked_mul(8)?)?;
        return (rest.is_empty() && is_scalar(types, field_ty)).then_some(slot);
    }
    None
}

/// The data offset of the scalar the projections `path` reach in the
/// structure or array of the type `ty` at `offset`; `None` when one of them
/// is not a field of a structure or an element at constant subscripts, or
/// the place is in or after a string.
fn within(
    types: &TypeTable,
    mut offset: DataOffset,
    mut ty: TypeId,
    path: &[Projection],
) -> Option<DataOffset> {
    for projection in path {
        let (before, next) = match (projection, types.kind(ty)?) {
            (Projection::Field(field), TypeKind::Structure { fields }) => {
                let at = field.index() as usize;
                let preceding = fields.get(..at)?;
                if preceding.iter().any(|field| has_string(types, field.ty)) {
                    return None;
                }
                let before = preceding.iter().try_fold(0_u32, |total, field| {
                    total.checked_add(slots(types, field.ty)?)
                })?;
                (before, fields.get(at)?.ty)
            }
            (Projection::Index(index), TypeKind::Array { .. }) => {
                if has_string(types, index.element()) {
                    return None;
                }
                let subscripts = constant_subscripts(index)?;
                let position = position(&subscripts, index.dimensions())?;
                (
                    position.checked_mul(slots(types, index.element())?)?,
                    index.element(),
                )
            }
            _ => return None,
        };
        offset = offset.checked_add(before.checked_mul(8)?)?;
        ty = next;
    }
    is_scalar(types, ty).then_some(offset)
}

/// The value of each subscript of `index`; `None` when one is not a
/// constant.
fn constant_subscripts(index: &ArrayIndex) -> Option<Vec<i32>> {
    index
        .subscripts()
        .iter()
        .map(|subscript| match constant(subscript)? {
            Const::I32(value) => Some(value),
            Const::Bool(_) | Const::I64(_) | Const::F32(_) | Const::F64(_) => None,
        })
        .collect()
}

/// The position of the element `subscripts` select in an array of
/// `dimensions`, both outermost first, counting row by row; `None` for a
/// subscript out of its bounds.
fn position(subscripts: &[i32], dimensions: &[(i32, i32)]) -> Option<u32> {
    if subscripts.len() != dimensions.len() {
        return None;
    }
    let mut position: u32 = 0;
    for (value, (lower, upper)) in subscripts.iter().zip(dimensions) {
        if value < lower || value > upper {
            return None;
        }
        let size = u32::try_from(i64::from(*upper) - i64::from(*lower) + 1).ok()?;
        let from_lower = u32::try_from(i64::from(*value) - i64::from(*lower)).ok()?;
        position = position.checked_mul(size)?.checked_add(from_lower)?;
    }
    Some(position)
}

/// Whether a value of the type `ty` is one slot of the data region.
fn is_scalar(types: &TypeTable, ty: TypeId) -> bool {
    match types.kind(ty) {
        Some(
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::Reference { .. },
        ) => true,
        Some(
            TypeKind::String(_)
            | TypeKind::Structure { .. }
            | TypeKind::Array { .. }
            | TypeKind::FunctionBlock { .. }
            | TypeKind::Program { .. },
        )
        | None => false,
    }
}

/// Whether the type `ty` is, or holds, a string.
fn has_string(types: &TypeTable, ty: TypeId) -> bool {
    match types.kind(ty) {
        Some(TypeKind::String(_)) => true,
        Some(TypeKind::Structure { fields }) => {
            fields.iter().any(|field| has_string(types, field.ty))
        }
        Some(TypeKind::Array { element, .. }) => has_string(types, *element),
        Some(
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::Reference { .. }
            | TypeKind::FunctionBlock { .. }
            | TypeKind::Program { .. },
        )
        | None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_when_one_dimension_then_distance_from_lower_bound() {
        assert_eq!(position(&[3], &[(1, 77)]), Some(2));
    }

    #[test]
    fn position_when_two_dimensions_then_row_by_row() {
        assert_eq!(position(&[2, 1], &[(1, 2), (0, 2)]), Some(4));
    }

    #[test]
    fn position_when_subscript_out_of_bounds_then_none() {
        assert_eq!(position(&[0], &[(1, 3)]), None);
    }

    #[test]
    fn position_when_subscript_count_differs_then_none() {
        assert_eq!(position(&[1], &[(1, 2), (1, 2)]), None);
    }

    #[test]
    fn field_index_when_whole_slots_from_base_then_slot_count() {
        assert_eq!(field_index(64, 64 + 3 * 8), Some(3));
    }

    #[test]
    fn field_index_when_before_base_then_none() {
        assert_eq!(field_index(64, 56), None);
    }

    #[test]
    fn field_index_when_beyond_field_index_then_none() {
        assert_eq!(field_index(0, 256 * 8), None);
    }

    #[test]
    fn field_index_when_not_whole_slot_then_none() {
        assert_eq!(field_index(0, 4), None);
    }
}
