//! How each function block instance is reached, and what a call of each user
//! function, function block and method needs, from the lowered declarations
//! (`declarations.rs`).

use std::collections::HashMap;

use ironplc_container::{FbTypeId, FunctionId, VarIndex};
use ironplc_ir::lowered::Program;
use ironplc_ir::lowered::StandardFunctionBlock;
use ironplc_ir::lowered::{FieldIdx, PouId, Section, TypeId, TypeKind, VarId};

use super::declarations::Storage;
use super::instance_run::run_slots;
use super::pous::{copy_slots, instance_type};
use super::region::Run;
use super::shape::ArrayShape;
use crate::body::slot_type;
use crate::compile::{
    FbFieldIndex, FbInstanceInfo, ParamPassing, StringParamInfo, StringVarInfo, UserFbTypeInfo,
    UserMethodInfo, VarTypeInfo, DEFAULT_VAR_TYPE_INFO, FIRST_USER_FB_TYPE_ID,
};
use crate::compile_array::dimensions_of_bounds;
use crate::compile_call::standard_fb_layout;
use crate::held_instances::{HeldField, HeldSlot, RegionField};
use crate::instance_arrays::FbArrayInfo;

/// How the body of a user function block, and its methods, reach the array
/// of function block instances of the type `ty` that a field of the block
/// holds, through the field's copy slot `var_index`, which holds the offset
/// of the first element while the body runs (REQ-LOW-codegen-232); `None`
/// within when `ty` is no array of instances, or their block has no layout.
/// Each instance of the block holds the array in its own run, which its
/// setup stores the offset of (`Region::instance`), so the entry has no data
/// offset of its own and nothing to set up.
pub(super) fn field_array(
    storage: &mut Storage,
    ty: TypeId,
    var_index: VarIndex,
) -> Option<Option<FbArrayInfo>> {
    let types = storage.region.lowering().types();
    let Some(shape) = super::region::instance_array_shape(types, ty) else {
        return Some(None);
    };
    // A block whose element the data region has no room left for has no
    // layout either.
    let stride = storage
        .region
        .instance_stride(shape.element)
        .filter(|stride| storage.region.end().checked_add(*stride).is_some());
    let Some(stride) = stride else {
        return Some(None);
    };
    let first = Run {
        start: 0,
        bytes: stride,
        held: Vec::new(),
    };
    let Some(first) = storage.blocks.instance(shape.element, var_index, first)? else {
        return Some(None);
    };
    let elements = shape.elements()?;
    Some(Some(FbArrayInfo {
        first,
        elements,
        dimensions: dimensions_of_bounds(&shape.dimensions),
        desc_index: storage.descriptors.instance_array(elements),
    }))
}

/// How the array of function block instances of the type `ty` in the slot
/// `var_index`, whose elements take `run` (`Region::instances`), is reached,
/// with the descriptor its subscripts are checked through; `None` within
/// when `ty` is no array of instances, or their block has no layout.
pub(super) fn instance_array(
    storage: &mut Storage,
    ty: TypeId,
    var_index: VarIndex,
    run: Run,
) -> Option<Option<FbArrayInfo>> {
    let types = storage.region.lowering().types();
    let shape = ArrayShape::of(types, ty)?;
    if !matches!(types.kind(shape.element)?, TypeKind::FunctionBlock { .. }) {
        return Some(None);
    }
    let elements = shape.elements()?;
    // An array of no elements has no first element.
    let stride = (elements > 0).then(|| storage.region.instance_stride(shape.element))??;
    // The first element's run, whose bytes are the stride; what it holds is
    // what every element holds, which the setup stores.
    let first = Run {
        start: run.start,
        bytes: stride,
        held: run.held,
    };
    let Some(first) = storage.blocks.instance(shape.element, var_index, first)? else {
        return Some(None);
    };
    Some(Some(FbArrayInfo {
        first,
        elements,
        dimensions: dimensions_of_bounds(&shape.dimensions),
        desc_index: storage.descriptors.instance_array(elements),
    }))
}

/// The function blocks an instance can be of.
pub(super) struct Blocks<'a> {
    lowering: &'a Program,
    /// The reachable user function blocks, which take the type ids from
    /// [`FIRST_USER_FB_TYPE_ID`] in this order.
    user: &'a [PouId],
    /// The standard function block each lowered POU without a body is.
    standard: &'a HashMap<PouId, StandardFunctionBlock>,
}

/// The fields of a function block, by the fields of its lowered type.
struct Fields {
    type_id: FbTypeId,
    /// Each field's index.
    indices: HashMap<FieldIdx, FbFieldIndex>,
    /// The type each field is operated and stored at.
    types: HashMap<FieldIdx, VarTypeInfo>,
}

impl<'a> Blocks<'a> {
    /// The function blocks of `lowering`: its reachable user blocks `user`,
    /// and the standard ones `standard` holds.
    pub(super) fn new(
        lowering: &'a Program,
        user: &'a [PouId],
        standard: &'a HashMap<PouId, StandardFunctionBlock>,
    ) -> Self {
        Self {
            lowering,
            user,
            standard,
        }
    }

    /// How the instance of the function block type `ty` in the slot
    /// `var_index`, whose fields take `run`, is reached; `None` within when
    /// its block has no layout.
    pub(super) fn instance(
        &self,
        ty: TypeId,
        var_index: VarIndex,
        run: Run,
    ) -> Option<Option<FbInstanceInfo>> {
        let TypeKind::FunctionBlock { body, .. } = self.lowering.types().kind(ty)? else {
            return None;
        };
        let Some(fields) = self.fields(*body)? else {
            return Some(None);
        };
        Some(Some(FbInstanceInfo {
            var_index,
            type_id: fields.type_id,
            data_offset: run.start,
            slots: run_slots(run.bytes),
            bytes: run.bytes,
            field_indices: fields.indices,
            field_types: fields.types,
            held: run.held,
        }))
    }

    /// How the body of a user function block, and its methods, reach the
    /// instance of the function block type `ty` that a field of the block
    /// holds, through the field's copy slot `var_index`; `None` within when
    /// `ty` is no function block type, or its block has no layout.
    pub(super) fn held_slot(&self, ty: TypeId, var_index: VarIndex) -> Option<Option<HeldSlot>> {
        let Some(TypeKind::FunctionBlock { body, .. }) = self.lowering.types().kind(ty) else {
            return Some(None);
        };
        let Some(fields) = self.fields(*body)? else {
            return Some(None);
        };
        Some(Some(HeldSlot {
            var_index,
            type_id: fields.type_id,
            field_indices: fields.indices,
            field_types: fields.types,
        }))
    }

    /// What a call of the user function block `block`, whose body is
    /// `function_id` and whose copy slots start at `var_offset`, needs, with
    /// its methods `methods`, by their lowered POUs, and the fields
    /// `region_fields` that hold a structure or an array in a run of their
    /// own.
    pub(super) fn block_type(
        &self,
        block: PouId,
        function_id: FunctionId,
        var_offset: VarIndex,
        methods: HashMap<PouId, UserMethodInfo>,
        region_fields: Vec<RegionField>,
    ) -> Option<UserFbTypeInfo> {
        let fields = self.fields(block)??;
        let types = self.lowering.types();
        let copy_slots = copy_slots(self.lowering, block)?;
        let mut held_fields = Vec::new();
        let mut array_fields = Vec::new();
        for (index, (idx, field)) in copy_slots.iter().enumerate() {
            if super::region::instance_array_shape(types, field.ty).is_some() {
                array_fields.push(FbFieldIndex::try_from(index).ok()?);
            }
            if let TypeKind::FunctionBlock { body, .. } = types.kind(field.ty)? {
                held_fields.push(HeldField {
                    field: *idx,
                    index: FbFieldIndex::try_from(index).ok()?,
                    block: *body,
                });
            }
        }
        Some(UserFbTypeInfo {
            type_id: fields.type_id,
            num_fields: copy_slots.len(),
            field_indices: fields.indices,
            function_id,
            var_offset: var_offset.raw(),
            field_types: fields.types,
            held_fields,
            region_fields,
            array_fields,
            methods,
        })
    }

    /// The fields of the function block whose body is `body`: a user
    /// block's copy slots, or a standard block's VM fields; `None` within
    /// when it is neither reachable nor standard.
    fn fields(&self, body: PouId) -> Option<Option<Fields>> {
        let types = self.lowering.types();
        if let Some(position) = self.user.iter().position(|user| *user == body) {
            let mut indices = HashMap::new();
            let mut field_types = HashMap::new();
            for (index, (idx, field)) in copy_slots(self.lowering, body)?.into_iter().enumerate() {
                indices.insert(idx, FbFieldIndex::try_from(index).ok()?);
                let held = slot_type(types, field.ty).unwrap_or(DEFAULT_VAR_TYPE_INFO);
                field_types.insert(idx, held);
            }
            let type_id = FIRST_USER_FB_TYPE_ID
                .raw()
                .checked_add(u16::try_from(position).ok()?)?;
            return Some(Some(Fields {
                type_id: FbTypeId::new(type_id),
                indices,
                types: field_types,
            }));
        }
        let Some(block) = self.standard.get(&body) else {
            return Some(None);
        };
        // The VM's block numbers its fields in the order the lowered type
        // declares them, whatever their names.
        let (type_id, _, declared) = standard_fb_layout(*block);
        let instance = instance_type(types, body)?;
        let mut indices = HashMap::new();
        let mut field_types = HashMap::new();
        for (position, field) in types.fields(instance)?.iter().enumerate() {
            let idx = types.field_idx(instance, position)?;
            if let Some(index) = FbFieldIndex::try_from(position)
                .ok()
                .filter(|index| *index < declared)
            {
                indices.insert(idx, index);
            }
            if let Some(held) = slot_type(types, field.ty) {
                field_types.insert(idx, held);
            }
        }
        Some(Some(Fields {
            type_id,
            indices,
            types: field_types,
        }))
    }
}

/// What a call of a function or a method needs to know of its variables,
/// gathered as they are laid out.
#[derive(Default)]
pub(super) struct Calling {
    /// How a call passes each `VAR_INPUT` and `VAR_IN_OUT`, in the order a
    /// call's normal form names them.
    pub(super) params: Vec<ParamPassing>,
    /// The slot of each `VAR_OUTPUT`.
    pub(super) outputs: HashMap<VarId, VarIndex>,
    /// Where in the data region each string `VAR_OUTPUT` is.
    pub(super) string_outputs: HashMap<VarId, StringVarInfo>,
}

impl Calling {
    /// Records the variable `var` of the section `section`, in the slot
    /// `index`, which holds the string `string` when it is one.
    pub(super) fn add(
        &mut self,
        section: Section,
        var: VarId,
        index: VarIndex,
        string: Option<StringVarInfo>,
    ) {
        match section {
            Section::InOut => self.params.push(ParamPassing::Reference),
            // A call copies a string argument into the parameter's run.
            Section::Input => self
                .params
                .push(string.map_or(ParamPassing::Value, |string| {
                    ParamPassing::String(StringParamInfo {
                        data_offset: string.data_offset,
                        max_length: string.max_length,
                        char_width: string.char_width,
                    })
                })),
            Section::Output => {
                self.outputs.insert(var, index);
                if let Some(string) = string {
                    self.string_outputs.insert(var, string);
                }
            }
            Section::Local
            | Section::Temporary
            | Section::Global
            | Section::Instance
            | Section::Internal => {}
        }
    }
}
