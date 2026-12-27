//! Addressing a place: the storage that holds one value in a single slot,
//! such as the target of an assignment (`a[i] := v`) or the base of a bit
//! access (`x.3`) or a partial access (`x.%B1`).
//!
//! [`Place::resolve`] works out where the value is from the [`Access`] that
//! names it. [`Place::emit_load`] and [`Place::emit_store_fitting`] then emit the
//! load and the store for that shape, so a caller that reads, modifies and
//! writes the value does not depend on the shape.
//!
//! A place's subscripts are any [`Subscript`]: the access's own.

use ironplc_container::ValueForm;
use ironplc_container::{SlotIndex, VarIndex};
use ironplc_ir::lowered::TypeTable;
use ironplc_ir::{Diagnostic, Label};
use ironplc_ir::{Located, SourceSpan};

use super::compile::{CompileContext, OpType, VarTypeInfo, DEFAULT_OP_TYPE};
use super::compile_array::{
    emit_flat_index, resolve_access, ArrayVarInfo, DimensionInfo, ResolvedAccess,
};
use super::compile_expr::{emit_load_in_out, emit_load_var, emit_store_var, emit_truncation};
use super::compile_struct::resolve_struct_field_access;
use super::compile_subscript::Subscript;
use crate::access::{Access, Field, Named};
use crate::compile_element_region::IndexedArray;
use crate::emit::Emitter;
use crate::held_instances::{reached_access, InstanceAt};

/// A place that holds one value in a single slot, with subscripts of type `S`.
pub(crate) struct Place<S> {
    address: Address<S>,
    /// The type of the value the place holds. `None` only for a variable the
    /// context records no type for, which is loaded and stored at the default
    /// type and not truncated.
    type_info: Option<VarTypeInfo>,
    /// How the value the place holds is held, which an access through a
    /// reference states so that the VM can check it against the variable
    /// the reference names. `None` until [`Place::holding`] gives it.
    form: Option<ValueForm>,
    /// Where the place is named, for a diagnostic about its subscripts.
    span: SourceSpan,
}

/// Where a [`Place`] is, which decides the opcodes that load and store it.
enum Address<S> {
    /// A variable: `LOAD_VAR` and `STORE_VAR`.
    Variable(VarIndex),
    /// What the reference in a slot refers to: the caller's variable for a
    /// `VAR_IN_OUT` parameter, or `p^` for a reference variable `p`.
    /// `LOAD_INDIRECT` and `STORE_INDIRECT` through the slot.
    Indirect(VarIndex),
    /// An element of the slot array `var_index` holds: an array, or a
    /// structure laid out as one. `LOAD_ARRAY` and `STORE_ARRAY`, or their
    /// `_DEREF` forms when `var_index` holds a reference to the array.
    Element {
        var_index: VarIndex,
        desc_index: u16,
        through_ref: bool,
        index: ElementIndex<S>,
    },
    /// A field of the function block instance at `instance`:
    /// `FB_LOAD_PARAM` and `FB_STORE_PARAM` on the instance it pushes.
    FbField { instance: InstanceAt<S>, field: u8 },
}

/// The name of the instance `record` is, for a diagnostic: the variable,
/// or for an element of an array of instances (`timers[i]`) the array.
fn instance_name<S>(record: &Access<S>) -> String {
    match record {
        Access::Index(index) => instance_name(&index.array),
        Access::Named(name) => name.to_string(),
        Access::Field(field) => field.field.to_string(),
        Access::Deref(reference) => instance_name(reference),
    }
}

/// The index of an [`Address::Element`] within its slot array.
enum ElementIndex<S> {
    /// A field of a structure, at a fixed slot.
    Slot(SlotIndex),
    /// An element of the array that the slot array is, at the flat index of
    /// `subscripts`, which the load or store checks.
    Subscripts {
        dimensions: Vec<DimensionInfo>,
        subscripts: Vec<S>,
    },
    /// An element of arrays that the slot array holds: an array field of a
    /// structure (`s.arr[i]`), an element of an array of structures
    /// (`a[i].field`), or an array field of one (`a[i].values[j]`). The slot
    /// is the sum of the flat index in each array, each checked against the
    /// array's own descriptor, plus `offset`.
    Held {
        arrays: Vec<IndexedArray<S>>,
        offset: SlotIndex,
    },
}

impl<S: Clone> Place<S> {
    /// Resolves the place that `base` names, of the types `types`.
    pub(crate) fn resolve(
        types: &TypeTable,
        ctx: &CompileContext,
        base: &Access<S>,
    ) -> Result<Self, Diagnostic> {
        let span = base.span();

        // A field at a fixed offset in a structure. In `a[i].field` and
        // `a[i].inner.field` the field is in an element of an array of
        // structures, which resolves below.
        if let Access::Field(structured) = base {
            if let Some(place) = Self::fb_field(ctx, structured)? {
                return Ok(place);
            }
            if crate::compile_array_struct::element_field_chain(structured).is_none() {
                let (var_index, desc_index, slot, type_info) =
                    resolve_struct_field_access(types, ctx, structured)?;
                return Ok(Place {
                    address: Address::Element {
                        var_index,
                        desc_index,
                        through_ref: false,
                        index: ElementIndex::Slot(slot),
                    },
                    type_info: Some(type_info),
                    form: None,
                    span,
                });
            }
        }

        Self::from_access(ctx, resolve_access(types, ctx, base)?, base.name(), span)
    }

    /// The field of a function block instance that `structured` names
    /// (`timer.Q`, `timers[i].Q`), or `None` when its record is not an
    /// instance. A field is operated at its declared type, and a store
    /// narrows to it as a store to a variable of that type does.
    pub(crate) fn fb_field(
        ctx: &CompileContext,
        structured: &Field<S>,
    ) -> Result<Option<Self>, Diagnostic> {
        let field = &structured.field;
        let Some(instance) = reached_access(ctx, &structured.record) else {
            return Ok(None);
        };
        let block = instance.block;
        let index = block
            .field_indices
            .get(&structured.idx)
            .copied()
            .ok_or_else(|| {
                Diagnostic::not_implemented(Label::span(
                    field.span(),
                    format!(
                        "Unknown field '{field}' on function block '{}' \
                     (a PROPERTY is not supported yet)",
                        instance_name(&structured.record)
                    ),
                ))
            })?;
        let type_info = block.field_types.get(&structured.idx).copied();
        Ok(Some(Place {
            address: Address::FbField {
                instance: instance.at,
                field: index,
            },
            type_info,
            form: None,
            span: field.span(),
        }))
    }

    /// Builds the place that `access`, already resolved from a variable
    /// reference, addresses. `name` is the variable when the reference is a
    /// plain name, and `span` is the reference.
    ///
    /// A field at a fixed offset in a structure has no [`ResolvedAccess`];
    /// [`Place::resolve`] addresses it.
    pub(crate) fn from_access(
        ctx: &CompileContext,
        access: ResolvedAccess<'_, S>,
        name: Option<&Named>,
        span: SourceSpan,
    ) -> Result<Self, Diagnostic> {
        let (address, type_info) = match access {
            ResolvedAccess::Scalar { .. } if is_string_variable(ctx, name) => {
                return Err(string_place(span));
            }
            ResolvedAccess::Scalar { var_index } => {
                (Address::Variable(var_index), variable_type_info(ctx, name))
            }
            ResolvedAccess::InOut { ref_slot } => {
                (Address::Indirect(ref_slot), variable_type_info(ctx, name))
            }
            ResolvedAccess::ArrayElement { info, subscripts } => {
                array_element(info, subscripts, false, &span)?
            }
            ResolvedAccess::DerefArrayElement { info, subscripts } => {
                array_element(info, subscripts, true, &span)?
            }
            ResolvedAccess::StructFieldArrayElement {
                var_index,
                desc_index,
                field_slot_offset,
                arrays,
                type_info,
            } => (
                Address::Element {
                    var_index,
                    desc_index,
                    through_ref: false,
                    index: ElementIndex::Held {
                        arrays,
                        offset: field_slot_offset,
                    },
                },
                Some(type_info),
            ),
            ResolvedAccess::StructFieldStringArrayElement(_) => return Err(string_place(span)),
        };
        Ok(Place {
            address,
            type_info,
            form: None,
            span,
        })
    }
}

impl<S> Place<S> {
    /// What the reference variable `reference` refers to: the place `p^`
    /// names. `target` is the type of the value there.
    ///
    /// Only a variable's reference is followed. A `VAR_IN_OUT` parameter's
    /// slot holds a reference to the caller's variable, not the reference
    /// to follow, so it is not one.
    pub(crate) fn through_reference<T>(
        ctx: &CompileContext,
        reference: &Access<T>,
        target: Option<VarTypeInfo>,
    ) -> Result<Self, Diagnostic> {
        let span = reference.span();
        let ref_slot = reference
            .name()
            .and_then(|name| ctx.var_index(name).ok())
            .ok_or_else(|| {
                Diagnostic::not_implemented(Label::span(
                    span.clone(),
                    "Dereference of a reference that is not in a variable",
                ))
            })?;
        Ok(Place {
            address: Address::Indirect(ref_slot),
            type_info: target,
            form: None,
            span,
        })
    }
}

impl<S> Place<S> {
    /// The same place, whose value is held as `form`: the form of the type
    /// the lowered program gives the place.
    pub(crate) fn holding(self, form: Option<ValueForm>) -> Self {
        Place { form, ..self }
    }

    /// Where the place is named.
    pub(crate) fn span(&self) -> &SourceSpan {
        &self.span
    }

    /// How the value the place holds is held, for an access through a
    /// reference to state.
    fn value_form(&self) -> Result<ValueForm, Diagnostic> {
        self.form.ok_or_else(|| {
            Diagnostic::internal_error_at(Label::span(
                self.span.clone(),
                "An access through a reference to a value of no known form",
            ))
        })
    }
}

impl<S: Subscript> Place<S> {
    /// The variable whose slot the place is, when it is the whole of one.
    pub(crate) fn variable(&self) -> Option<VarIndex> {
        match &self.address {
            Address::Variable(var_index) => Some(*var_index),
            Address::Indirect(_) | Address::Element { .. } | Address::FbField { .. } => None,
        }
    }

    pub(crate) fn op_type(&self) -> OpType {
        self.type_info
            .map(|ti| (ti.op_width, ti.signedness))
            .unwrap_or(DEFAULT_OP_TYPE)
    }

    /// Pushes the value the place holds.
    pub(crate) fn emit_load(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        match &self.address {
            Address::Variable(var_index) => emit_load_var(emitter, *var_index, self.op_type()),
            Address::Indirect(ref_slot) => emit_load_in_out(emitter, *ref_slot, self.value_form()?),
            Address::FbField { instance, field } => {
                instance.emit_load(emitter, ctx)?;
                emitter.emit_fb_load_param(*field);
                emitter.emit_swap();
                emitter.emit_pop();
            }
            Address::Element {
                var_index,
                desc_index,
                through_ref,
                index,
            } => {
                index.emit(emitter, ctx, *var_index, &self.span)?;
                if *through_ref {
                    emitter.emit_load_array_deref(*var_index, *desc_index, self.value_form()?);
                } else {
                    emitter.emit_load_array(*var_index, *desc_index);
                }
            }
        }
        Ok(())
    }

    /// Whether [`Place::emit_reference`] pushes a reference to the place: an
    /// element of the slot array a variable holds, an array element or a
    /// structure field, or what the reference in a slot refers to.
    pub(crate) fn is_referable(&self) -> bool {
        matches!(
            self.address,
            Address::Element {
                through_ref: false,
                ..
            } | Address::Indirect(_)
        )
    }

    /// Pushes a reference to the place, which [`Place::is_referable`]: for
    /// an element, a data-region reference, its index checked as a load
    /// checks it, then `REF_ELEM`; for what a slot refers to, the reference
    /// the slot holds. A `VAR_IN_OUT` parameter bound to it then reads and
    /// writes the place itself.
    pub(crate) fn emit_reference(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        match &self.address {
            Address::Element {
                var_index,
                desc_index,
                through_ref: false,
                index,
            } => {
                index.emit(emitter, ctx, *var_index, &self.span)?;
                emitter.emit_ref_elem(*var_index, *desc_index);
                Ok(())
            }
            Address::Indirect(ref_slot) => {
                emitter.emit_load_var_i64(*ref_slot);
                Ok(())
            }
            Address::Variable(_) | Address::Element { .. } | Address::FbField { .. } => {
                Err(Diagnostic::internal_error_at(Label::span(
                    self.span.clone(),
                    "A reference to a place this backend has no reference to",
                )))
            }
        }
    }

    /// Compiles the value `push` leaves on the stack and stores it in the
    /// place, for a value that already fits the place's type, as every value
    /// the lowered program stores does (REQ-LOW-lowering-046).
    /// `FB_STORE_PARAM` takes its instance below the value, so a field's
    /// instance is pushed first.
    pub(crate) fn emit_assign_fitting(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
        push: impl FnOnce(&mut Emitter, &mut CompileContext) -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic> {
        match &self.address {
            Address::FbField { instance, field } => {
                instance.emit_load(emitter, ctx)?;
                push(emitter, ctx)?;
                emitter.emit_fb_store_param(*field);
                emitter.emit_pop();
                Ok(())
            }
            Address::Variable(_) | Address::Indirect(_) | Address::Element { .. } => {
                push(emitter, ctx)?;
                self.emit_store_fitting(emitter, ctx)
            }
        }
    }

    /// Truncates the value on the stack to the place's type.
    fn emit_truncation(&self, emitter: &mut Emitter) {
        if let Some(type_info) = self.type_info {
            emit_truncation(emitter, type_info);
        }
    }

    /// Loads the value the place holds, lets `modify` replace it on the
    /// stack, and stores the result truncated to the place's type.
    ///
    /// The address is emitted once and kept on the stack for the store, so
    /// the place's subscripts are evaluated once (REQ-LOW-codegen-121).
    pub(crate) fn emit_update(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
        modify: impl FnOnce(&mut Emitter, &mut CompileContext) -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic> {
        let truncate = |emitter: &mut Emitter| self.emit_truncation(emitter);
        match &self.address {
            Address::Variable(var_index) => {
                emit_load_var(emitter, *var_index, self.op_type());
                modify(emitter, ctx)?;
                truncate(emitter);
                emit_store_var(emitter, *var_index, self.op_type());
            }
            Address::Indirect(ref_slot) => {
                let form = self.value_form()?;
                emitter.emit_load_var_i64(*ref_slot);
                emitter.emit_dup();
                emitter.emit_load_indirect(form);
                modify(emitter, ctx)?;
                truncate(emitter);
                emitter.emit_swap();
                emitter.emit_store_indirect(form);
            }
            // `FB_LOAD_PARAM` leaves the instance below the value, where
            // `FB_STORE_PARAM` takes it.
            Address::FbField { instance, field } => {
                instance.emit_load(emitter, ctx)?;
                emitter.emit_fb_load_param(*field);
                modify(emitter, ctx)?;
                truncate(emitter);
                emitter.emit_fb_store_param(*field);
                emitter.emit_pop();
            }
            Address::Element {
                var_index,
                desc_index,
                through_ref,
                index,
            } => {
                index.emit(emitter, ctx, *var_index, &self.span)?;
                emitter.emit_dup();
                if *through_ref {
                    emitter.emit_load_array_deref(*var_index, *desc_index, self.value_form()?);
                } else {
                    emitter.emit_load_array(*var_index, *desc_index);
                }
                modify(emitter, ctx)?;
                truncate(emitter);
                emitter.emit_swap();
                if *through_ref {
                    emitter.emit_store_array_deref(*var_index, *desc_index, self.value_form()?);
                } else {
                    emitter.emit_store_array(*var_index, *desc_index);
                }
            }
        }
        Ok(())
    }

    /// Pops a value that already fits the place's type, as every value the
    /// lowered program stores does (REQ-LOW-lowering-046), and stores it in
    /// the place.
    pub(crate) fn emit_store_fitting(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        match &self.address {
            Address::Variable(var_index) => emit_store_var(emitter, *var_index, self.op_type()),
            Address::Indirect(ref_slot) => {
                emitter.emit_load_var_i64(*ref_slot);
                emitter.emit_store_indirect(self.value_form()?);
            }
            Address::FbField { instance, field } => {
                instance.emit_load(emitter, ctx)?;
                emitter.emit_swap();
                emitter.emit_fb_store_param(*field);
                emitter.emit_pop();
            }
            Address::Element {
                var_index,
                desc_index,
                through_ref,
                index,
            } => {
                index.emit(emitter, ctx, *var_index, &self.span)?;
                if *through_ref {
                    emitter.emit_store_array_deref(*var_index, *desc_index, self.value_form()?);
                } else {
                    emitter.emit_store_array(*var_index, *desc_index);
                }
            }
        }
        Ok(())
    }
}

impl<S: Subscript> ElementIndex<S> {
    /// Pushes the index in the slot array that the variable `var_index`
    /// holds.
    fn emit(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
        var_index: VarIndex,
        span: &SourceSpan,
    ) -> Result<(), Diagnostic> {
        match self {
            ElementIndex::Slot(slot) => {
                let slot_const = ctx.add_i32_constant(slot.raw() as i32);
                emitter.emit_load_const_i32(slot_const);
            }
            ElementIndex::Subscripts {
                dimensions,
                subscripts,
            } => emit_flat_index(emitter, ctx, subscripts, dimensions, span)?,
            ElementIndex::Held { arrays, offset } => {
                for (k, array) in arrays.iter().enumerate() {
                    array.emit_checked_position(emitter, ctx, var_index)?;
                    if k > 0 {
                        emitter.emit_add_i64();
                    }
                }
                let offset_const = ctx.add_i64_constant(offset.raw() as i64);
                emitter.emit_load_const_i64(offset_const);
                emitter.emit_add_i64();
            }
        }
        Ok(())
    }
}

/// The address and type of an element of an array variable, or of the array
/// a reference variable refers to when `through_ref` is set.
fn array_element<S>(
    info: &ArrayVarInfo,
    subscripts: Vec<S>,
    through_ref: bool,
    span: &SourceSpan,
) -> Result<(Address<S>, Option<VarTypeInfo>), Diagnostic> {
    if info.is_string_element {
        return Err(string_place(span.clone()));
    }
    let address = Address::Element {
        var_index: info.var_index,
        desc_index: info.desc_index,
        through_ref,
        index: ElementIndex::Subscripts {
            dimensions: info.dimensions.clone(),
            subscripts,
        },
    };
    Ok((address, Some(info.element_var_type_info)))
}

/// The type of the variable `name`, when the reference is a plain name.
fn variable_type_info(ctx: &CompileContext, name: Option<&Named>) -> Option<VarTypeInfo> {
    name.and_then(|name| ctx.var_type_info(name))
}

/// Returns `true` if `name` is a STRING variable, or a string field of the
/// function block whose body is compiled, whose slot holds the offset of
/// the string.
fn is_string_variable(ctx: &CompileContext, name: Option<&Named>) -> bool {
    name.is_some_and(|name| {
        ctx.string_var(name).is_some() || ctx.string_fields.get(&name.stored).is_some()
    })
}

/// A STRING lives in the data region rather than in one slot, so it is not a
/// place.
fn string_place(span: SourceSpan) -> Diagnostic {
    Diagnostic::not_implemented(Label::span(
        span,
        "Bit or partial access of a STRING is not supported",
    ))
}
