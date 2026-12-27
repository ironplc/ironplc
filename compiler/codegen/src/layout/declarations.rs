//! The layout built from the lowered declarations
//! (`specs/design/lowered-program.md`, "`CompileContext`").
//!
//! It numbers the variable-table slots from the execution model's globals
//! and each body's declarations, in the order the body declares them:
//!
//! 1. the globals, the compiler-provided ones first, then those of the
//!    resource that runs the program;
//! 2. the program's fields, `VAR_TEMP` and the globals a PLCopen program
//!    declares in its interface;
//! 3. each user function, in library order: its `VAR_INPUT` and
//!    `VAR_IN_OUT`, then its other variables, then its result and the
//!    result's scratch slot, if it takes one;
//! 4. each user function block, in library order: one copy slot for each of
//!    its own inputs, then outputs, then locals; then one slot for each of
//!    its `VAR_TEMP`, which a call copies to and from no instance; then each
//!    method, laid out as a function is, with a result slot whether it
//!    returns one or not.
//!
//! A structure with a structure or array field, and an array of structures,
//! take a scratch slot after their own. When a reachable block has a
//! structure or array field with a run of its own (`held_instances.rs`),
//! the program, each function, each block and each method take one more
//! scratch slot after their own, which a copy into such a field of an
//! instance takes the field's data offset in.
//!
//! Each slot that holds one value is operated at its type, the one a
//! `VAR_IN_OUT` or `VAR_OUTPUT` of a function or method refers to for one
//! of those; a compiler-provided global has none.
//!
//! Each string has a run of the data region of its own ([`super::region`]),
//! but a function's `VAR_IN_OUT`, which refers to its caller's. An array,
//! a structure, an array of structures and what a reference refers to are
//! reached through the container's array descriptors, which the
//! declarations add in the walk's order ([`super::descriptors`]). A
//! structure's and an array of structures' entry names its lowered type,
//! whose fields an access selects ([`super::entries`]). A function block
//! instance's fields, and what a call of each user function, function block
//! and method needs, come from the same declarations ([`super::calls`]), and
//! so do the debug entries of the variables and of the strings of the
//! globals and the program, and of each enumeration type
//! ([`super::debug_vars`]).
//!
//! The bodies are compiled against this layout ([`Layout::install`]), which
//! gives each body where its variables are ([`super::bodies`]). Each
//! declaration is checked within the limits of the bytecode format first
//! ([`super::limits`]).

use std::collections::HashMap;

use ironplc_container::{ArrayDescriptor, ContainerBuilder, VarIndex};
use ironplc_ir::lowered::StandardFunctionBlock;
use ironplc_ir::lowered::{Declaration, Program};
use ironplc_ir::lowered::{Nullability, PouId, Section, TypeId, TypeKind, TypeTable, VarId};
use ironplc_ir::{Diagnostic, Label};

use super::bodies::FunctionReturn;
use super::calls::{Blocks, Calling};
use super::debug_vars::DebugVars;
use super::descriptors::Descriptors;
use super::entries;
use super::names::{ScopeId, Scoped};
use super::pous::{
    block_frame, copy_slots, frame, globals, instance_type, named, named_field, Pous,
};
use super::region::{has_field_run, string_at, FieldRuns, Region};
use super::shape::ArrayShape;
use super::var_table::Counter;
use super::{BlockLayout, FunctionLayout, MethodLayout};
use crate::access::{Named, Stored};
use crate::body::slot_type;
use crate::compile::{
    CompileContext, FbInstanceInfo, OpType, StringReturnInfo, StringVarInfo, UserFbTypeInfo,
    UserFunctionInfo, UserMethodInfo, VarTypeInfo, DEFAULT_OP_TYPE,
};
use crate::compile_array::ArrayVarInfo;
use crate::compile_array_struct::StructArrayVarInfo;
use crate::compile_reference::StringRefInfo;
use crate::compile_struct::StructVarInfo;
use crate::held_instances::{HeldSlot, StringField};
use crate::instance_arrays::FbArrayInfo;

/// What the layout built from the lowered declarations knows of each name:
/// its slot, the type the slot is operated at, a string's run of the data
/// region, how an array, a structure, an array of structures, what a
/// reference refers to and a function block instance are reached, and
/// whether it is a function's `VAR_IN_OUT`; where the region ends; the
/// array descriptors, by index; and what a call of each user function,
/// function block and method needs.
#[derive(Default)]
pub(crate) struct Layout {
    pub(super) slots: Scoped<VarIndex>,
    pub(super) var_types: Scoped<VarTypeInfo>,
    pub(super) string_vars: Scoped<StringVarInfo>,
    pub(super) array_vars: Scoped<ArrayVarInfo>,
    pub(super) struct_vars: Scoped<StructVarInfo>,
    pub(super) struct_array_vars: Scoped<StructArrayVarInfo>,
    pub(super) string_refs: Scoped<StringRefInfo>,
    pub(super) region_refs: Scoped<u16>,
    pub(super) field_runs: FieldRuns,
    pub(super) fb_instances: Scoped<FbInstanceInfo>,
    pub(super) fb_arrays: Scoped<FbArrayInfo>,
    pub(super) held_slots: Scoped<HeldSlot>,
    pub(super) string_fields: Scoped<StringField>,
    pub(super) in_out_params: Scoped<()>,
    /// The slot of each scope that a copy into the structure or array a
    /// field of an instance holds takes the field's data offset in.
    pub(super) region_scratch: HashMap<ScopeId, VarIndex>,
    pub(super) data_end: u32,
    pub(super) descriptors: Vec<ArrayDescriptor>,
    /// What a call of each user function needs, by its lowered POU.
    pub(super) user_functions: HashMap<PouId, UserFunctionInfo>,
    /// What a call of each user function block and its methods needs, by
    /// the block's lowered POU.
    pub(super) user_fb_types: HashMap<PouId, UserFbTypeInfo>,
    /// The debug entries of the variables, the strings and the
    /// enumeration types.
    pub(super) debug: DebugVars,
    /// Where each user function's variables are, in library order.
    pub(super) functions: Vec<FunctionLayout>,
    /// Where each user function block's copy slots and its methods'
    /// variables are, in library order.
    pub(super) blocks: Vec<BlockLayout>,
    /// How many slots the globals and the program's variables take.
    pub(super) program_slots: u16,
    /// The scope the program's body is compiled in.
    pub(super) program: ScopeId,
    /// How many slots the variable table holds.
    pub(super) slot_end: VarIndex,
    /// Whether every slot fits the variable table.
    pub(super) counter: Counter,
    /// How many slots the globals and the program count so far.
    counted: usize,
}

/// What the bodies are compiled with, of a [`Layout`] once it is installed.
pub(crate) struct Bodies {
    /// Where each user function's variables are, in library order.
    pub(crate) functions: Vec<FunctionLayout>,
    /// Where each user function block's copy slots and its methods'
    /// variables are, in library order.
    pub(crate) blocks: Vec<BlockLayout>,
    /// How many slots the globals and the program's variables take.
    pub(crate) program_slots: u16,
    /// How many slots the variable table holds.
    pub(crate) slots: VarIndex,
}

/// Where a variable the layout gives storage to is: its slot, where its run
/// of the data region starts, if it has one, and its scratch slot, if it
/// takes one.
pub(super) struct Placed {
    pub(super) index: VarIndex,
    pub(super) start: Option<u32>,
    pub(super) scratch: Option<VarIndex>,
}

/// What the declarations reserve as the walk visits them: the runs of the
/// data region, and the array descriptors; and the function blocks an
/// instance can be of.
pub(super) struct Storage<'a> {
    pub(super) region: Region<'a>,
    pub(super) descriptors: Descriptors<'a>,
    pub(super) blocks: Blocks<'a>,
}

impl Layout {
    /// The layout of the declarations of `lowering`, whose program the
    /// container runs is the POU `program`, and the standard function block
    /// each POU that stands for one is, `standard_blocks`. A declaration
    /// that needs more slots than the variable table holds is P9997.
    pub(crate) fn of(
        lowering: &Program,
        program: PouId,
        standard_blocks: &HashMap<PouId, StandardFunctionBlock>,
    ) -> Result<Self, Diagnostic> {
        let span = lowering
            .pous()
            .name(program)
            .map(|name| name.span())
            .unwrap_or_default();
        let no_layout = || {
            Diagnostic::internal_error_at(Label::span(
                span.clone(),
                "The lowered declarations give no layout",
            ))
        };
        let pous = Pous::of(lowering, program).ok_or_else(no_layout)?;
        super::limits::check(lowering, &pous).ok_or_else(no_layout)??;
        let layout = Self::of_complete(lowering, &pous, standard_blocks).ok_or_else(no_layout)?;
        layout.counter.check(&span)?;
        Ok(layout)
    }

    /// The layout of the declarations of `lowering`, every one of which
    /// lowered and is within the limits, of the POUs `pous`; `None` when
    /// they are not the program's.
    fn of_complete(
        lowering: &Program,
        pous: &Pous,
        standard_blocks: &HashMap<PouId, StandardFunctionBlock>,
    ) -> Option<Self> {
        let types = lowering.types();
        let mut storage = Storage {
            region: Region::new(lowering, &pous.blocks, standard_blocks),
            descriptors: Descriptors::new(types),
            blocks: Blocks::new(lowering, &pous.blocks, standard_blocks),
        };
        let mut layout = Self {
            program: ScopeId::Pou(pous.program),
            ..Self::default()
        };

        // Whether a copy can go into the structure or array a field of an
        // instance holds, which every scope then takes a scratch slot for.
        let mut region_fields = false;
        for block in &pous.blocks {
            let fields = copy_slots(lowering, *block)?;
            region_fields |= fields
                .iter()
                .any(|(_, field)| has_field_run(types, field.ty));
        }

        let program_declarations = lowering.declarations(pous.program)?;
        for (var, system) in globals(lowering) {
            if system {
                // The runtime writes a compiler-provided global, which a
                // body reads at its type.
                let name = named(lowering, var)?;
                let ty = lowering.variables().get(var)?.ty();
                let held = slot_type(types, ty);
                let index = layout.insert_counted(ScopeId::Global, name.stored, held);
                layout.debug.system(types, index, &name.name, ty);
            } else if !program_declarations.contains(&Declaration::Variable(var)) {
                // A global the program declares is laid out with its
                // variables.
                layout.insert_variable(ScopeId::Global, &mut storage, var)?;
            }
        }
        let program_type = instance_type(types, pous.program)?;
        for declaration in program_declarations {
            match declaration {
                Declaration::Field(idx) => {
                    let field = types.fields(program_type)?.get(idx.index() as usize)?;
                    layout.insert_named(
                        layout.program,
                        &mut storage,
                        named_field(program_type, *idx, field),
                        field.ty,
                        field.section,
                        field.constant,
                    )?;
                }
                Declaration::Variable(var) => {
                    layout.insert_variable(layout.program, &mut storage, *var)?;
                }
                Declaration::External(_) => {}
            }
        }
        if region_fields {
            let scratch = layout.count();
            layout.region_scratch.insert(layout.program, scratch);
        }

        // Saturated: a count past the table has marked it full.
        let mut next = VarIndex::new(u16::try_from(layout.counted).unwrap_or(u16::MAX));
        layout.program_slots = next.raw();
        for (function_id, function) in pous.functions() {
            let scope = ScopeId::Pou(function);
            let frame = frame(lowering, function)?;
            let var_offset = next;
            let mut calling = Calling::default();
            let mut own = Vec::new();
            for var in frame.variables {
                let name = named(lowering, var)?;
                let section = lowering.variables().get(var)?.section();
                if keeps_own(types, section, held(lowering, var)?) {
                    own.push((name.stored, held(lowering, var)?, next));
                }
                // A `VAR_IN_OUT` refers to its caller's variable.
                let string = if section == Section::InOut {
                    layout.in_out_params.insert(scope, name.stored, ());
                    None
                } else {
                    let held = held(lowering, var)?;
                    layout.insert_reference(&mut storage, scope, name.stored, held, next)?;
                    layout.insert_string(&mut storage, scope, name.stored, held)?
                };
                calling.add(section, var, next, string);
                layout.debug.local(
                    types,
                    next,
                    function_id,
                    Some(section),
                    &name.name,
                    held(lowering, var)?,
                );
                layout.insert(scope, name.stored, next, held_type(lowering, var));
                next = layout.counter.after(next);
            }
            // A function declared without a return type has no result, and
            // so no slot for one (REQ-LOW-codegen-226).
            let mut return_slot = None;
            let mut return_string = None;
            let mut return_struct_desc_index = None;
            if let Some(result) = frame.result {
                let name = named(lowering, result)?;
                let result_index = next;
                layout.debug.result(
                    types,
                    next,
                    function_id,
                    &name.name,
                    held(lowering, result)?,
                );
                layout.insert(scope, name.stored, next, held_type(lowering, result));
                next = layout.counter.after(next);
                let ty = held(lowering, result)?;
                return_string = layout.insert_string(&mut storage, scope, name.stored, ty)?;
                if matches!(types.kind(ty), Some(TypeKind::Structure { .. })) {
                    let data_offset = storage.region.structure(ty)?;
                    let slots = storage.descriptors.structure(ty)?;
                    return_struct_desc_index = Some(slots.desc_index);
                    // A structure result takes its scratch slot after it, as
                    // a global's or the program's variable does, and the
                    // function's run counts it. The result is a result
                    // parameter, which refers to the caller's structure.
                    let scratch_index = needs_scratch(types, ty).then_some(next);
                    if scratch_index.is_some() {
                        layout.counter.slot(usize::from(next.raw()));
                        next = layout.counter.after(next);
                    }
                    let entry = entries::structure(
                        ty,
                        result_index,
                        Some(data_offset),
                        scratch_index,
                        slots,
                    );
                    layout.struct_vars.insert(scope, name.stored, entry);
                }
                return_slot = Some(FunctionReturn {
                    var_index: result_index,
                    op_type: loaded_at(held_type(lowering, result)),
                });
            }
            next = layout.insert_frame_storage(&mut storage, scope, own, next)?;
            next = layout.insert_region_scratch(scope, region_fields, next);
            let info = UserFunctionInfo {
                function_id,
                var_offset,
                num_params: u16::try_from(calling.params.len()).ok()?,
                params: calling.params,
                return_string_info: return_string.map(|string| StringReturnInfo {
                    data_offset: string.data_offset,
                    max_length: string.max_length,
                    char_width: string.char_width,
                }),
                return_struct_desc_index,
                has_return_value: return_slot.is_some(),
                outputs: calling.outputs,
                string_outputs: calling.string_outputs,
            };
            layout.functions.push(FunctionLayout {
                function_id,
                scope,
                num_locals: next.raw() - var_offset.raw(),
                num_params: info.num_params,
                result: return_slot,
                return_string_info: info.return_string_info.clone(),
            });
            layout.user_functions.insert(function, info);
        }
        for (function_id, block) in pous.blocks() {
            let field_var_off = next;
            let scope = ScopeId::Pou(block);
            let mut own = Vec::new();
            let mut fields = Vec::new();
            for (name, ty, section) in block_frame(lowering, block)? {
                if section == Some(Section::Temporary) {
                    if keeps_own(types, Section::Temporary, ty) {
                        own.push((name.stored, ty, next));
                    }
                } else if has_field_run(types, ty) {
                    fields.push((name.stored, ty, next));
                }
                layout
                    .debug
                    .local(types, next, function_id, section, &name.name, ty);
                // A string field has a run in each instance instead, which
                // its copy slot holds the offset of.
                if section == Some(Section::Temporary) || !has_field_run(types, ty) {
                    layout.insert_string(&mut storage, scope, name.stored, ty)?;
                }
                layout.insert_reference(&mut storage, scope, name.stored, ty, next)?;
                layout.insert(scope, name.stored, next, slot_type(types, ty));
                // A field that holds an instance is reached through its copy
                // slot; an instance in `VAR_TEMP` has a run of its own
                // instead (`insert_frame_storage`).
                if section != Some(Section::Temporary) {
                    if let Some(held) = storage.blocks.held_slot(ty, next)? {
                        layout.held_slots.insert(scope, name.stored, held);
                    }
                    if let Some(array) = super::calls::field_array(&mut storage, ty, next)? {
                        layout.fb_arrays.insert(scope, name.stored, array);
                    }
                }
                next = layout.counter.after(next);
            }
            next = layout.insert_frame_storage(&mut storage, scope, own, next)?;
            let (region_fields_of_block, after) =
                layout.insert_field_storage(&mut storage, scope, fields, field_var_off, next)?;
            next = layout.insert_region_scratch(scope, region_fields, after);
            let mut body = BlockLayout {
                function_id,
                scope,
                num_locals: next.raw() - field_var_off.raw(),
                methods: Vec::new(),
            };
            let mut methods = HashMap::new();
            for (method_id, method) in pous.methods(block) {
                let scope = ScopeId::Pou(method);
                let frame = frame(lowering, method)?;
                let param_var_off = next;
                let mut current = next;
                let mut calling = Calling::default();
                let mut own = Vec::new();
                for var in frame.variables {
                    let name = named(lowering, var)?;
                    let section = lowering.variables().get(var)?.section();
                    if keeps_own(types, section, held(lowering, var)?) {
                        own.push((name.stored, held(lowering, var)?, current));
                    }
                    // A call copies a string argument into the run of the
                    // parameter, a `VAR_IN_OUT`'s too.
                    let held_ty = held(lowering, var)?;
                    let string = layout.insert_string(&mut storage, scope, name.stored, held_ty)?;
                    let section = lowering.variables().get(var)?.section();
                    calling.add(section, var, current, string);
                    layout.debug.local(
                        types,
                        current,
                        method_id,
                        Some(section),
                        &name.name,
                        held_ty,
                    );
                    layout.insert(scope, name.stored, current, held_type(lowering, var));
                    current = layout.counter.after(current);
                }
                let has_return_value = frame.result.is_some();
                // A method has a result slot whether it returns a result or
                // not.
                let return_var_index = current;
                let mut return_op_type = DEFAULT_OP_TYPE;
                if let Some(result) = frame.result {
                    let slot = held_type(lowering, result);
                    return_op_type = loaded_at(slot);
                    layout.debug.result(
                        types,
                        current,
                        method_id,
                        &named(lowering, result)?.name,
                        held(lowering, result)?,
                    );
                    layout.insert(scope, Stored::Var(result), current, slot);
                }
                current = layout.counter.after(current);
                current = layout.insert_frame_storage(&mut storage, scope, own, current)?;
                current = layout.insert_region_scratch(scope, region_fields, current);
                // The next method's slots follow this method's own.
                next = current;
                let info = UserMethodInfo {
                    function_id: method_id,
                    param_var_off: param_var_off.raw(),
                    num_params: u16::try_from(calling.params.len()).ok()?,
                    params: calling.params,
                    has_return_value,
                    outputs: calling.outputs,
                    string_outputs: calling.string_outputs,
                };
                body.methods.push(MethodLayout {
                    function_id: method_id,
                    scope,
                    // The method's frame spans its block's copy slots, the
                    // earlier methods' slots and its own.
                    num_locals: current.raw() - field_var_off.raw(),
                    num_params: info.num_params,
                    return_var_index,
                    return_op_type,
                    has_return_value,
                    copy: None,
                });
                methods.insert(method, info);
            }
            // The copies of the methods the block inherits that its bodies
            // call on the instance they run on (REQ-LOW-codegen-222).
            for (copy_id, method) in pous.copies(block) {
                let copy =
                    layout.copy(&mut storage.region, lowering, block, copy_id, method, next)?;
                if let Some((copy, info, after)) = copy {
                    body.methods.push(copy);
                    methods.insert(method, info);
                    next = after;
                }
            }
            // The body's frame, and each method's and copy's, spans the
            // block's copy slots and every method's and copy's slots, so a
            // body reads the outputs of a method it calls on the instance it
            // runs on (REQ-LOW-codegen-222).
            let span = next.raw() - field_var_off.raw();
            body.num_locals = span;
            for method in &mut body.methods {
                method.num_locals = span;
            }
            layout.blocks.push(body);
            let info = storage.blocks.block_type(
                block,
                function_id,
                field_var_off,
                methods,
                region_fields_of_block,
            )?;
            layout.user_fb_types.insert(block, info);
        }
        layout.slot_end = next;
        layout.data_end = storage.region.end();
        layout.field_runs = storage.region.take_field_runs();
        layout.descriptors = storage.descriptors.into_added();
        layout.debug.enumerations(types);
        Some(layout)
    }

    /// Makes this layout the one `ctx` compiles the bodies against
    /// (REQ-LOW-codegen-199), its array descriptors the ones `builder`
    /// holds, and its debug entries the ones the container holds; and gives
    /// what each body is compiled with.
    pub(crate) fn install(
        self,
        ctx: &mut CompileContext,
        builder: &mut ContainerBuilder,
    ) -> Result<Bodies, Diagnostic> {
        for descriptor in &self.descriptors {
            builder.add_strided_array_descriptor(
                descriptor.element_type,
                descriptor.total_elements,
                descriptor.element_extra,
                descriptor.element_stride,
            );
        }
        let (max_string_capacity, has_wide_string) =
            self.temporary_buffers(ctx.lowering()?.types());
        ctx.variables = self.slots;
        ctx.var_types = self.var_types;
        ctx.string_vars = self.string_vars;
        ctx.array_vars = self.array_vars;
        ctx.struct_vars = self.struct_vars;
        ctx.struct_array_vars = self.struct_array_vars;
        ctx.string_refs = self.string_refs;
        ctx.region_refs = self.region_refs;
        ctx.field_runs = self.field_runs;
        ctx.fb_instances = self.fb_instances;
        ctx.fb_arrays = self.fb_arrays;
        ctx.held_slots = self.held_slots;
        ctx.string_fields = self.string_fields;
        ctx.in_out_params = self.in_out_params;
        ctx.region_scratch = self.region_scratch;
        ctx.scope = self.program;
        ctx.user_functions = self.user_functions;
        ctx.user_fb_types = self.user_fb_types;
        ctx.data_region_offset = self.data_end;
        ctx.max_string_capacity = max_string_capacity;
        ctx.has_wide_string = has_wide_string;
        *builder = self.debug.add_to(std::mem::take(builder));
        Ok(Bodies {
            functions: self.functions,
            blocks: self.blocks,
            program_slots: self.program_slots,
            slots: self.slot_end,
        })
    }

    /// What the temporary buffers are sized for: the largest capacity of a
    /// string the layout holds, and whether a string of a global or the
    /// program, an array of strings or a string field of a function block,
    /// which is loaded as an element of one, is wide. A wide string of a function,
    /// a function block or a method does not size them (`compile_fn.rs`).
    /// Its structures' fields are those of their types in `types`.
    pub(super) fn temporary_buffers(&self, types: &TypeTable) -> (u16, bool) {
        let strings: Vec<_> = self.string_vars.entries().collect();
        let arrays: Vec<_> = self
            .array_vars
            .entries()
            .filter(|(_, array)| array.is_string_element)
            .collect();
        let capacity =
            strings
                .iter()
                .map(|(_, string)| string.max_length)
                .chain(arrays.iter().map(|(_, array)| array.string_max_len))
                .chain(
                    self.string_fields
                        .entries()
                        .map(|(_, field)| field.max_length),
                )
                .chain(self.struct_vars.entries().flat_map(|(_, entry)| {
                    entries::struct_capacities(types, entry, &self.descriptors)
                }))
                .chain(self.struct_array_vars.entries().flat_map(|(_, entry)| {
                    entries::struct_array_capacities(entry, &self.descriptors)
                }))
                .max()
                .unwrap_or(0);
        let wide = strings
            .iter()
            .filter(|(scope, _)| *scope == ScopeId::Global || *scope == self.program)
            .any(|(_, string)| string.char_width.is_wide())
            || arrays
                .iter()
                .any(|(_, array)| array.string_char_width.is_wide())
            || self
                .string_fields
                .entries()
                .any(|(_, field)| field.char_width.is_wide());
        (capacity, wide)
    }

    /// Records `stored` in `scope` at the slot `index`, operated at `held`;
    /// the table is marked full when it has no slot `index`.
    fn insert(
        &mut self,
        scope: ScopeId,
        stored: Stored,
        index: VarIndex,
        held: Option<VarTypeInfo>,
    ) {
        let index = self.counter.slot(usize::from(index.raw()));
        if let Some(held) = held {
            self.var_types.insert(scope, stored, held);
        }
        self.slots.insert(scope, stored, index);
    }

    /// Records the variable `var` in `scope`, the globals' or the
    /// program's, as [`Layout::insert_named`] does.
    fn insert_variable(&mut self, scope: ScopeId, storage: &mut Storage, var: VarId) -> Option<()> {
        let lowering = storage.region.lowering();
        let variable = lowering.variables().get(var)?;
        let (ty, section) = (variable.ty(), variable.section());
        let constant = variable.is_constant();
        self.insert_named(
            scope,
            storage,
            named(lowering, var)?,
            ty,
            Some(section),
            constant,
        )
    }

    /// Records `name`, of the type `ty`, in `scope`, the globals' or the
    /// program's, at the next slot the globals and the program count, and
    /// its scratch slot after it if it takes one; and reserves its run of
    /// the data region and its array descriptors, if it has any. `constant`
    /// is whether it is `CONSTANT`.
    fn insert_named(
        &mut self,
        scope: ScopeId,
        storage: &mut Storage,
        name: Named,
        ty: TypeId,
        section: Option<Section>,
        constant: bool,
    ) -> Option<()> {
        let types = storage.region.lowering().types();
        let run = storage.region.variable(ty)?;
        let start = run.as_ref().map(|run| run.start);
        let string = match (types.kind(ty), start) {
            (Some(TypeKind::String(shape)), Some(start)) => Some(string_at(start, *shape)?),
            _ => None,
        };
        if let Some(string) = &string {
            self.string_vars.insert(scope, name.stored, string.clone());
        }
        let index = self.insert_counted(scope, name.stored, slot_type(types, ty));
        self.debug
            .declared(types, index, section, &name.name, ty, string.as_ref());
        if constant {
            self.debug.constant(index);
        }
        match (types.kind(ty), run) {
            (Some(TypeKind::FunctionBlock { .. }), Some(run)) => {
                if let Some(instance) = storage.blocks.instance(ty, index, run)? {
                    self.fb_instances.insert(scope, name.stored, instance);
                }
            }
            (Some(TypeKind::Array { .. }), Some(run)) => {
                if let Some(array) = super::calls::instance_array(storage, ty, index, run)? {
                    self.fb_arrays.insert(scope, name.stored, array);
                }
            }
            _ => {}
        }
        let placed = Placed {
            index,
            start,
            scratch: needs_scratch(types, ty).then(|| self.count()),
        };
        self.insert_storage(storage, scope, name.stored, ty, placed)
    }

    /// Gives each of `aggregates`, a structure, an array or a function block
    /// instance of the frame of `scope` with its type and slot, a run of the
    /// data region of its own, its array descriptors and, when it takes one,
    /// a scratch slot, from `next` on, after the frame's other slots so that
    /// a function's parameters stay first; and returns the slot after the
    /// last scratch slot. An instance's run holds its fields and those of
    /// what they hold, as a program's instance's does. The run is static:
    /// IEC 61131-3 forbids recursion, so a frame is never live twice
    /// (ADR-0046, ADR-0068).
    fn insert_frame_storage(
        &mut self,
        storage: &mut Storage,
        scope: ScopeId,
        aggregates: Vec<(Stored, TypeId, VarIndex)>,
        mut next: VarIndex,
    ) -> Option<VarIndex> {
        let types = storage.region.lowering().types();
        for (stored, ty, index) in aggregates {
            let run = storage.region.variable(ty)??;
            let start = run.start;
            if let Some(TypeKind::FunctionBlock { .. }) = types.kind(ty) {
                if let Some(instance) = storage.blocks.instance(ty, index, run)? {
                    self.fb_instances.insert(scope, stored, instance);
                }
            }
            let scratch = if needs_scratch(types, ty) {
                let scratch = self.counter.slot(usize::from(next.raw()));
                next = self.counter.after(next);
                Some(scratch)
            } else {
                None
            };
            let placed = Placed {
                index,
                start: Some(start),
                scratch,
            };
            self.insert_storage(storage, scope, stored, ty, placed)?;
        }
        Some(next)
    }

    /// Adds the array descriptors of `stored`, of the type `ty`, in `scope`,
    /// which is where `placed` says, and records how it is reached: as a
    /// structure or an array of structures, as an array, with its scratch
    /// slot when it is an array of arrays, and through the strings or the
    /// whole of what it refers to, of those it is.
    pub(super) fn insert_storage(
        &mut self,
        storage: &mut Storage,
        scope: ScopeId,
        stored: Stored,
        ty: TypeId,
        placed: Placed,
    ) -> Option<()> {
        let Placed {
            index,
            start,
            scratch: scratch_index,
        } = placed;
        let types = storage.region.lowering().types();
        let reached = storage.descriptors.variable(ty, index, start)?;
        if let Some(slots) = reached.slots {
            let data_offset = start;
            if matches!(types.kind(ty)?, TypeKind::Structure { .. }) {
                let entry = entries::structure(ty, index, data_offset, scratch_index, slots);
                self.struct_vars.insert(scope, stored, entry);
            } else {
                let entry =
                    entries::struct_array(types, ty, index, data_offset, scratch_index, slots)?;
                self.struct_array_vars.insert(scope, stored, entry);
            }
        }
        let array = reached.array.map(|array| ArrayVarInfo {
            scratch_var_index: scratch_index,
            ..array
        });
        self.insert_reached(scope, stored, array, reached.string_ref, reached.region_ref);
        Some(())
    }

    /// Records how `stored` in `scope` is reached as an array, through the
    /// strings it refers to and through the descriptor that sizes what it
    /// refers to, of those it has.
    fn insert_reached(
        &mut self,
        scope: ScopeId,
        stored: Stored,
        array: Option<ArrayVarInfo>,
        string_ref: Option<StringRefInfo>,
        region_ref: Option<u16>,
    ) {
        if let Some(array) = array {
            self.array_vars.insert(scope, stored, array);
        }
        if let Some(string_ref) = string_ref {
            self.string_refs.insert(scope, stored, string_ref);
        }
        if let Some(region_ref) = region_ref {
            self.region_refs.insert(scope, stored, region_ref);
        }
    }

    /// Reserves the run of the data region that `stored`, of a function, a
    /// function block or a method, holds in `scope` when its type `ty` is a
    /// string, and returns where it is.
    fn insert_string(
        &mut self,
        storage: &mut Storage,
        scope: ScopeId,
        stored: Stored,
        ty: TypeId,
    ) -> Option<Option<StringVarInfo>> {
        let Some(TypeKind::String(shape)) = storage.region.lowering().types().kind(ty) else {
            return Some(None);
        };
        let string = storage.region.string(*shape)?;
        self.string_vars.insert(scope, stored, string.clone());
        Some(Some(string))
    }

    /// Adds the array descriptors that `stored`, of a function or a function
    /// block, whose slot is `index`, reaches its target through in `scope`
    /// when its type `ty` is a reference.
    fn insert_reference(
        &mut self,
        storage: &mut Storage,
        scope: ScopeId,
        stored: Stored,
        ty: TypeId,
        index: VarIndex,
    ) -> Option<()> {
        let types = storage.region.lowering().types();
        if let Some(TypeKind::Reference { target, .. }) = types.kind(ty) {
            let reached = storage.descriptors.reference(*target, index)?;
            self.insert_reached(
                scope,
                stored,
                reached.array,
                reached.string_ref,
                reached.region_ref,
            );
        }
        Some(())
    }

    /// Records `stored` in `scope` at the next slot the globals and the
    /// program count.
    fn insert_counted(
        &mut self,
        scope: ScopeId,
        stored: Stored,
        held: Option<VarTypeInfo>,
    ) -> VarIndex {
        let index = self.count();
        self.insert(scope, stored, index, held);
        index
    }

    /// The next slot the globals and the program count, which their
    /// variables and their scratch slots are numbered from.
    fn count(&mut self) -> VarIndex {
        let index = self.counter.slot(self.counted);
        self.counted += 1;
        index
    }
}

/// The type a result held at `held` is loaded at: a string or a structure
/// result lives in the data region, and its slot holds a data offset at the
/// default type.
pub(super) fn loaded_at(held: Option<VarTypeInfo>) -> OpType {
    held.map(|info| (info.op_width, info.signedness))
        .unwrap_or(DEFAULT_OP_TYPE)
}

/// The type the slot of the variable `var` of a function or method is
/// operated at: that of what it [holds](held).
pub(super) fn held_type(lowering: &Program, var: VarId) -> Option<VarTypeInfo> {
    slot_type(lowering.types(), held(lowering, var)?)
}

/// The type of what the variable `var` of a function or method holds: for
/// a `VAR_IN_OUT`, a `VAR_OUTPUT` or a result parameter, which lowering
/// makes a reference to the caller's place, the type of what it refers to.
pub(super) fn held(lowering: &Program, var: VarId) -> Option<TypeId> {
    let types = lowering.types();
    let ty = lowering.variables().get(var)?.ty();
    Some(match types.reference(ty) {
        Some((target, Nullability::NonNull)) => target,
        Some((_, Nullability::Nullable)) | None => ty,
    })
}

/// Whether a variable of a function's, method's or function block's frame,
/// of the section `section` and the type `ty`, has storage of its own in
/// the data region: a structure or an array, but one of instances, that is
/// a `VAR_INPUT`, `VAR` or `VAR_TEMP`, and a function block instance that
/// is a `VAR` or `VAR_TEMP`, which starts again on every call
/// (REQ-LOW-codegen-202). A `VAR_IN_OUT` refers to its caller's variable,
/// lowering does not lower an aggregate `VAR_OUTPUT` of a function or method
/// yet, and an instance `VAR_INPUT` would be copied in from its argument,
/// which this backend does not do yet.
fn keeps_own(types: &TypeTable, section: Section, ty: TypeId) -> bool {
    if let Some(TypeKind::FunctionBlock { .. }) = types.kind(ty) {
        return matches!(section, Section::Local | Section::Temporary);
    }
    let aggregate = match types.kind(ty) {
        Some(TypeKind::Structure { .. }) => true,
        Some(TypeKind::Array { .. }) => !ArrayShape::of(types, ty).is_some_and(|shape| {
            matches!(
                types.kind(shape.element),
                Some(TypeKind::FunctionBlock { .. } | TypeKind::Program { .. })
            )
        }),
        Some(
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::String(_)
            | TypeKind::FunctionBlock { .. }
            | TypeKind::Program { .. }
            | TypeKind::Reference { .. },
        )
        | None => false,
    };
    aggregate
        && matches!(
            section,
            Section::Input | Section::Local | Section::Temporary
        )
}

/// Whether a variable of the type `ty` takes a scratch slot: a structure
/// with a field that is a structure or an array, an array of structures, or
/// an array of arrays, which a string access, or a copy into a field, an
/// element or an inner array, reaches through the scratch slot.
pub(super) fn needs_scratch(types: &TypeTable, ty: TypeId) -> bool {
    match types.kind(ty) {
        Some(TypeKind::Array { element, .. })
            if matches!(types.kind(*element), Some(TypeKind::Array { .. })) =>
        {
            true
        }
        Some(TypeKind::Structure { fields }) => fields.iter().any(|field| {
            matches!(
                types.kind(field.ty),
                Some(TypeKind::Structure { .. } | TypeKind::Array { .. })
            )
        }),
        Some(TypeKind::Array { .. }) => ArrayShape::of(types, ty).is_some_and(|shape| {
            matches!(types.kind(shape.element), Some(TypeKind::Structure { .. }))
        }),
        Some(
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::String(_)
            | TypeKind::FunctionBlock { .. }
            | TypeKind::Program { .. }
            | TypeKind::Reference { .. },
        )
        | None => false,
    }
}
