//! Arrays of function block instances (`timers : ARRAY[1..2] OF TON`).
//!
//! The layout keeps an array of instances as one run of the data region:
//! each element an instance, its fields then what they hold, one after
//! another at a fixed stride (`layout/instance_run.rs`). The array's slot
//! holds the data offset of its first element, and the setup stores the
//! offset of what each element's fields hold in those fields, as it does
//! for an instance variable (REQ-LOW-codegen-231).
//!
//! An element, `timers[i]`, is the instance at the array's offset plus the
//! position its subscripts give, checked against the array
//! (REQ-LOW-codegen-099), times the stride. A call of it, a read or write of
//! one of its fields and a call of one of its methods push that offset
//! where they would push an instance variable's ([`InstanceAt::Element`]).
//!
//! An array of instances in a function, a method or a function block, or
//! held by a field of a function block, is not laid out yet, so an element
//! of one is not reached (P9999).

use ironplc_container::VarIndex;
use ironplc_ir::{Diagnostic, SourceSpan};

use crate::access::Named;
use crate::compile::{CompileContext, FbInstanceInfo};
use crate::compile_array::DimensionInfo;
use crate::compile_element_region::{emit_offset_in, IndexedArray};
use crate::compile_subscript::Subscript;
use crate::emit::Emitter;
use crate::held_instances::{InstanceAt, InstanceBlock, Reached};
use crate::layout::array_slots;

/// The layout of an array of function block instances.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FbArrayInfo {
    /// The first element, kept as an instance variable is: its slot is the
    /// array's, its data offset the array's, its bytes the stride from one
    /// element to the next, and its block's type and fields every
    /// element's. What it holds is what every element holds, which the
    /// setup stores.
    pub(crate) first: FbInstanceInfo,
    /// How many elements the array has.
    pub(crate) elements: u32,
    /// The array's dimensions, whose strides count elements.
    pub(crate) dimensions: Vec<DimensionInfo>,
    /// The descriptor a subscript is checked through: a slot for each
    /// element.
    pub(crate) desc_index: u16,
}

impl FbArrayInfo {
    /// How many slots the elements and what they hold take, one after
    /// another from the first element's data offset on.
    pub(crate) fn slots(&self) -> Option<u32> {
        array_slots(self.first.bytes, self.elements)
    }
}

/// An element of an array of instances that subscripts select.
pub(crate) struct InstanceElement<S> {
    /// The array's slot.
    var_index: VarIndex,
    /// The array, and the subscripts that select the element.
    array: IndexedArray<S>,
}

impl<S: Subscript> InstanceElement<S> {
    /// Pushes the data offset of the element's fields.
    pub(crate) fn emit_load(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        emit_offset_in(
            emitter,
            ctx,
            self.var_index,
            std::slice::from_ref(&self.array),
            0,
        )
    }
}

/// The element of the array of instances `array` the layout keeps as a
/// variable that `subscripts`, named at `span`, select; `None` when `array`
/// is no such array.
pub(crate) fn element<'c, S>(
    ctx: &'c CompileContext,
    array: &Named,
    subscripts: Vec<S>,
    span: SourceSpan,
) -> Option<Reached<'c, S>> {
    let info = ctx.fb_array(array)?;
    let first = &info.first;
    let indexed = IndexedArray::of_instances(
        info.dimensions.clone(),
        subscripts,
        first.bytes,
        info.desc_index,
        span,
    );
    Some(Reached {
        at: InstanceAt::Element(Box::new(InstanceElement {
            var_index: first.var_index,
            array: indexed,
        })),
        block: InstanceBlock {
            type_id: first.type_id,
            field_indices: &first.field_indices,
            field_types: &first.field_types,
        },
    })
}
