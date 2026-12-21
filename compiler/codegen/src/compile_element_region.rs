//! Locating a structure or array that a variable's region holds at a
//! position subscripts give, which a copy moves whole.
//!
//! The layout keeps a structure, an array of structures and an array of
//! arrays as one run of the data region, with every structure and array it
//! holds inside it, to any depth: a structure's fields one after another,
//! an array of structures' elements one after another, and an array of
//! arrays as the array it flattens to (ADR-0023). So a structure or array
//! reached from such a variable through fields and arrays is a run of the
//! variable's region: an element of an array of structures, `ps[i]`, a
//! structure or array field of one, `ps[i].tl`, an inner array of an array
//! of arrays, `rows[i]`, and any of them reached through another,
//! `recs[i].m[j]` and `qs[i].ps[j]`. A field adds a fixed offset; an array
//! adds the offset its subscripts give, which is known only when the code
//! runs.
//!
//! The subscripts of each array are checked against that array before the
//! offset is used (REQ-LOW-codegen-099), and the `Index` projections of an
//! array of arrays together against the whole array it flattens to, as an
//! element of one is (REQ-LOW-codegen-215).
//!
//! An array of strings holds its strings one after another, each the size
//! of its string region (ADR-0054), so an inner array of strings is the run
//! of the strings its subscripts select, counted in strings rather than in
//! slots.

use std::cmp::Ordering;
use std::collections::HashMap;

use ironplc_container::{VarIndex, SLOT_BYTES};
use ironplc_ir::lowered::{TypeId, TypeKind, TypeTable};
use ironplc_ir::{Diagnostic, SourceSpan};

use crate::access::{Access, Named};
use crate::compile::{string_region_size, CompileContext};
use crate::compile_array::{dimensions_of_bounds, emit_flat_index, DimensionInfo};
use crate::compile_subscript::Subscript;
use crate::emit::Emitter;
use crate::layout::{slots, string_shape, ArrayShape};

/// A structure or array that the region of a variable holds at a position
/// the subscripts of one or more arrays give: the value starts
/// `byte_offset` bytes from the start of the region, plus the offset each
/// array's subscripts give.
pub(crate) struct ElementRegion<S> {
    /// The variable whose data region holds the value.
    pub var_index: VarIndex,
    /// The arrays the value is reached through, outermost first.
    pub arrays: Vec<IndexedArray<S>>,
    /// Where the value starts when every subscript selects the first
    /// element, from the start of the variable's region, in bytes.
    pub byte_offset: u32,
    /// The descriptor that sizes the value.
    pub desc_index: u16,
    /// The variable's scratch slot, which a copy into the value names it
    /// through.
    pub scratch_var_index: VarIndex,
}

/// An array an [`ElementRegion`] is reached through, and the subscripts
/// that select from it: all of its dimensions, or the leading ones of an
/// array of arrays, which select an inner array.
pub(crate) struct IndexedArray<S> {
    /// The dimensions the subscripts select over, with each stride counted
    /// in the array's units: slots, or strings for an array of strings.
    dimensions: Vec<DimensionInfo>,
    /// The subscripts, outermost first.
    subscripts: Vec<S>,
    /// The bytes one unit takes.
    unit_bytes: u32,
    /// The descriptor that sizes the whole array, in its units.
    desc_index: u16,
    /// How the position is checked against the array.
    check: Check,
    /// Where the array is named, for diagnostics.
    span: SourceSpan,
}

/// How the position subscripts give is checked against the array.
enum Check {
    /// `LOAD_ARRAY` through the array's descriptor, whose value is dropped:
    /// it traps `ArrayIndexOutOfBounds` for a slot outside the array. The
    /// array is a run of whole slots of the variable's region, so the slot
    /// it loads is no further from the start of the region than the array
    /// is long, and lies in the region.
    Load,
    /// A comparison with the `total` strings of the array, then `LOAD_ARRAY`
    /// through the array's descriptor only for a position outside it, where
    /// it traps `ArrayIndexOutOfBounds` before it loads. A string is not a
    /// slot, so the slot a load of a position inside would read can lie past
    /// the end of a region of short strings.
    Compare { total: u32 },
}

impl<S: Subscript> ElementRegion<S> {
    /// Pushes the data offset of the value, in 64-bit arithmetic, as an
    /// element's flat index is computed: the position each array's
    /// subscripts give, checked against the array and scaled to bytes, plus
    /// the data offset of the variable and the value's offset in it.
    pub(crate) fn emit_offset(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        emit_offset_in(emitter, ctx, self.var_index, &self.arrays, self.byte_offset)
    }
}

/// Pushes the data offset of what the region of the variable in the slot
/// `var_index` holds through `arrays`, `byte_offset` bytes on from where
/// their first elements are, in 64-bit arithmetic: the position each array's
/// subscripts give, checked against the array and scaled to bytes, plus the
/// variable's data offset and `byte_offset`.
pub(crate) fn emit_offset_in<S: Subscript>(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    var_index: VarIndex,
    arrays: &[IndexedArray<S>],
    byte_offset: u32,
) -> Result<(), Diagnostic> {
    for (position, array) in arrays.iter().enumerate() {
        array.emit_checked_position(emitter, ctx, var_index)?;
        let unit_bytes = ctx.add_i64_constant(i64::from(array.unit_bytes));
        emitter.emit_load_const_i64(unit_bytes);
        emitter.emit_mul_i64();
        if position > 0 {
            emitter.emit_add_i64();
        }
    }
    emitter.emit_load_var_i64(var_index);
    emitter.emit_add_i64();
    if byte_offset != 0 {
        let offset = ctx.add_i64_constant(i64::from(byte_offset));
        emitter.emit_load_const_i64(offset);
        emitter.emit_add_i64();
    }
    Ok(())
}

impl<S> IndexedArray<S> {
    /// An array whose elements take whole slots, held in a variable's
    /// region, that `subscripts` select from over `dimensions`, whose
    /// strides count slots, and that `desc_index` sizes in slots. It is
    /// named at `span`.
    pub(crate) fn of_slots(
        dimensions: Vec<DimensionInfo>,
        subscripts: Vec<S>,
        desc_index: u16,
        span: SourceSpan,
    ) -> Self {
        Self {
            dimensions,
            subscripts,
            unit_bytes: SLOT_BYTES,
            desc_index,
            check: Check::Load,
            span,
        }
    }
}

impl<S> IndexedArray<S> {
    /// An array of function block instances, each `stride` bytes on from
    /// the last, held in a variable's region, that `subscripts` select from
    /// over `dimensions`, whose strides count elements. `desc_index` sizes
    /// it in slots, one for each element, which its region holds
    /// (`Region::instances`). It is named at `span`.
    pub(crate) fn of_instances(
        dimensions: Vec<DimensionInfo>,
        subscripts: Vec<S>,
        stride: u32,
        desc_index: u16,
        span: SourceSpan,
    ) -> Self {
        Self {
            dimensions,
            subscripts,
            unit_bytes: stride,
            desc_index,
            check: Check::Load,
            span,
        }
    }
}

impl<S: Subscript> IndexedArray<S> {
    /// Pushes the position the subscripts give, in the array's units from
    /// its start, after checking that it lies in the array. The array's
    /// descriptor is reached through `var_index`, the variable whose region
    /// holds it.
    ///
    /// Constant subscripts need no run-time check: each one is checked
    /// against its dimension when the position is computed.
    pub(crate) fn emit_checked_position(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
        var_index: VarIndex,
    ) -> Result<(), Diagnostic> {
        emit_flat_index(emitter, ctx, &self.subscripts, &self.dimensions, &self.span)?;
        if self
            .subscripts
            .iter()
            .all(|subscript| subscript.literal().is_some())
        {
            return Ok(());
        }
        match self.check {
            Check::Load => {
                emitter.emit_dup();
                emitter.emit_load_array(var_index, self.desc_index);
                emitter.emit_pop();
            }
            Check::Compare { total } => {
                let inside = emitter.create_label();
                emitter.emit_dup();
                let total = ctx.add_i64_constant(i64::from(total));
                emitter.emit_load_const_i64(total);
                // Unsigned, so that a negative position is outside too.
                emitter.emit_ge_u64();
                emitter.emit_jmp_if_not(inside);
                emitter.emit_dup();
                emitter.emit_load_array(var_index, self.desc_index);
                emitter.emit_pop();
                emitter.bind_label(inside);
            }
        }
        Ok(())
    }
}

/// The [`ElementRegion`] `access`, a value of the type `value`, names: a
/// structure or array the layout keeps in the region of a structure, an
/// array of structures or an array of arrays, reached through at least one
/// array. `None` for any other access.
pub(crate) fn element_region<S: Clone>(
    types: &TypeTable,
    ctx: &CompileContext,
    access: &Access<S>,
    value: TypeId,
) -> Option<ElementRegion<S>> {
    let walked = walk(types, ctx, access)?;
    if walked.arrays.is_empty() {
        return None;
    }
    let ty = walked.ty.unwrap_or(value);
    Some(ElementRegion {
        var_index: walked.root.var_index,
        arrays: walked.arrays,
        byte_offset: walked.byte_offset,
        desc_index: *walked.root.regions.get(&ty)?,
        scratch_var_index: walked.root.scratch_var_index?,
    })
}

/// What a walk of an access from its variable reaches.
struct Walked<'ctx, S> {
    /// The variable whose region holds what is reached.
    root: Root<'ctx>,
    /// The arrays reached through, outermost first.
    arrays: Vec<IndexedArray<S>>,
    /// Where what is reached starts when every subscript selects the first
    /// element, from the start of the variable's region, in bytes.
    byte_offset: u32,
    /// The type of what is reached; `None` for an inner array of an array
    /// of arrays, whose type the array's shape does not name.
    ty: Option<TypeId>,
}

/// The variable a [`Walked`] access starts from.
struct Root<'ctx> {
    var_index: VarIndex,
    scratch_var_index: Option<VarIndex>,
    /// The descriptor that sizes each structure or array the variable
    /// holds, by its type.
    regions: &'ctx HashMap<TypeId, u16>,
}

/// An array the layout keeps in a variable's region, before its subscripts
/// select from it.
struct Array {
    /// The innermost element, as the array is laid out.
    element: TypeId,
    /// Every dimension of the array as it is laid out, with each stride
    /// counted in elements.
    dimensions: Vec<DimensionInfo>,
    /// The descriptor that sizes the whole array.
    desc_index: u16,
}

/// Walks `access` from the variable it starts from, through structure
/// fields and arrays; `None` when the layout keeps what it reaches
/// otherwise.
fn walk<'ctx, S: Clone>(
    types: &TypeTable,
    ctx: &'ctx CompileContext,
    access: &Access<S>,
) -> Option<Walked<'ctx, S>> {
    match access {
        // A structure, which a chain of fields starts from.
        Access::Named(name) => {
            let info = ctx.struct_var(name)?;
            Some(Walked {
                root: Root {
                    var_index: info.var_index,
                    scratch_var_index: info.scratch_var_index,
                    regions: &info.regions,
                },
                arrays: Vec::new(),
                byte_offset: 0,
                ty: Some(info.ty),
            })
        }
        Access::Field(selected) => {
            let mut walked = walk(types, ctx, &selected.record)?;
            let (slot, ty) = crate::compile_struct::field_in(types, walked.ty?, selected).ok()?;
            let field_bytes = slot.raw().checked_mul(SLOT_BYTES)?;
            walked.byte_offset = walked.byte_offset.checked_add(field_bytes)?;
            walked.ty = Some(ty);
            Some(walked)
        }
        Access::Index(index) => {
            // The `Index` projections of an array of arrays select from the
            // one array it flattens to, outermost first.
            let mut groups = vec![index.subscripts.as_slice()];
            let mut base = index.array.as_ref();
            while let Access::Index(inner) = base {
                groups.push(inner.subscripts.as_slice());
                base = inner.array.as_ref();
            }
            let subscripts: Vec<S> = groups.into_iter().rev().flatten().cloned().collect();
            let (mut walked, array) = match base {
                Access::Named(name) => array_variable(ctx, name)?,
                Access::Field(_) => {
                    let walked = walk(types, ctx, base)?;
                    let ty = walked.ty?;
                    let shape = ArrayShape::of(types, ty)?;
                    let array = Array {
                        element: shape.element,
                        dimensions: dimensions_of_bounds(&shape.dimensions),
                        desc_index: *walked.root.regions.get(&ty)?,
                    };
                    (walked, array)
                }
                Access::Index(_) | Access::Deref(_) => return None,
            };
            let (indexed, ty) = select(types, array, subscripts, base.span())?;
            walked.arrays.push(indexed);
            walked.ty = ty;
            Some(walked)
        }
        Access::Deref(_) => None,
    }
}

/// The variable `name` as an array the layout keeps in its region with
/// what it holds: an array of structures, or an array of arrays, which
/// takes a scratch slot; and the array it is.
fn array_variable<'ctx, S>(
    ctx: &'ctx CompileContext,
    name: &Named,
) -> Option<(Walked<'ctx, S>, Array)> {
    if let Some(info) = ctx.struct_array_var(name) {
        let walked = walked_from(info.var_index, info.scratch_var_index, &info.regions);
        let array = Array {
            element: info.element,
            dimensions: dimensions_of_bounds(&info.dimensions),
            desc_index: info.desc_index,
        };
        return Some((walked, array));
    }
    let info = ctx
        .array_var(name)
        .filter(|info| !info.is_ref && info.scratch_var_index.is_some())?;
    let walked = walked_from(info.var_index, info.scratch_var_index, &info.regions);
    let array = Array {
        element: info.element,
        dimensions: info.dimensions.clone(),
        desc_index: info.desc_index,
    };
    Some((walked, array))
}

/// A walk that starts at the start of the region of the variable whose
/// slot is `var_index`.
fn walked_from<S>(
    var_index: VarIndex,
    scratch_var_index: Option<VarIndex>,
    regions: &HashMap<TypeId, u16>,
) -> Walked<'_, S> {
    Walked {
        root: Root {
            var_index,
            scratch_var_index,
            regions,
        },
        arrays: Vec::new(),
        byte_offset: 0,
        ty: None,
    }
}

/// The selection `subscripts` make from `array`, named at `span`, and the
/// type of what they select: an element, for a subscript per dimension, or
/// an inner array, whose type is not named, for fewer.
fn select<S>(
    types: &TypeTable,
    array: Array,
    subscripts: Vec<S>,
    span: SourceSpan,
) -> Option<(IndexedArray<S>, Option<TypeId>)> {
    let ty = match subscripts.len().cmp(&array.dimensions.len()) {
        Ordering::Equal => Some(array.element),
        Ordering::Less => None,
        Ordering::Greater => return None,
    };
    let total = array
        .dimensions
        .iter()
        .try_fold(1u32, |total, dim| total.checked_mul(dim.size))?;
    let mut dimensions = array.dimensions;
    dimensions.truncate(subscripts.len());
    let (unit_bytes, check) = if let TypeKind::String(shape) = types.kind(array.element)? {
        let (max_length, char_width) = string_shape(*shape)?;
        let unit_bytes = string_region_size(max_length, char_width);
        (unit_bytes, Check::Compare { total })
    } else {
        // Each element takes the same whole number of slots, so a position
        // counted in slots selects one.
        let element_slots = slots(types, array.element)?;
        for dim in &mut dimensions {
            dim.stride = dim.stride.checked_mul(element_slots)?;
        }
        (SLOT_BYTES, Check::Load)
    };
    let indexed = IndexedArray {
        dimensions,
        subscripts,
        unit_bytes,
        desc_index: array.desc_index,
        check,
        span,
    };
    Some((indexed, ty))
}
