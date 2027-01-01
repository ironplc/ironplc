//! Reaching a field of an instance: the one module that says what a read, a
//! write and an address of a field emit.
//!
//! A body reaches a field in one of two ways, and this module answers for
//! both:
//!
//! - **This field of the body's instance** ([`body_instance_field`],
//!   [`stored_field`], [`BodyField`]). A call copies each field of the
//!   instance into a slot of the block before the body runs, and back after
//!   it, so the body reaches a field of the instance it runs on in that
//!   slot: `LOAD_VAR` and `STORE_VAR`. The program's body reaches the
//!   program's variables, the fields of its instance, in their slots too.
//! - **This field of that instance** ([`InstanceField`], [`FieldOf`]). A
//!   field of any other instance is reached through the instance: the data
//!   offset of the instance's fields is pushed, and `FB_LOAD_PARAM` and
//!   `FB_STORE_PARAM` read and write the field at its index.
//!
//! A field that is one slot is read and written as the value it is. A field
//! that holds a string, a structure, an array or an instance holds the data
//! offset of that (`held_instances.rs`), so reaching what it holds starts
//! from that offset: [`InstanceField::emit_held`] and
//! [`BodyField::emit_instance`] push it, and the string instructions read it
//! from the slot ([`BodyField::emit_load_string`]). The two are told apart
//! here, though they emit the same instruction today, so that a field which
//! comes to hold its value in the instance itself changes this module alone.
//!
//! What pushes "that instance" is not this module's: an instance variable,
//! an element of an array of instances and the instance a call runs on are
//! [`InstanceAt`]'s and the call sites'.
//!
//! What is left to the storage of a variable: a place inside a structure or
//! an array that a field of the body's instance holds, the whole of such a
//! structure or array, what a reference in such a field refers to, and the
//! fused compare-and-branch on such a field. The instructions for those name
//! a slot, and the layout keeps the field's slot under the name
//! [`stored_field`] gives, as it keeps a variable's.

use ironplc_container::VarIndex;
use ironplc_ir::lowered::{
    FieldIdx, Nullability, Program, Projection, TypeId, TypeKind, TypeTable,
};
use ironplc_ir::{Diagnostic, Label, Located};

use crate::access::{Access, Field, Named, Stored};
use crate::compile::{CompileContext, FbFieldIndex, OpType, VarTypeInfo};
use crate::compile_expr::{emit_load_var, emit_store_var};
use crate::compile_subscript::Subscript;
use crate::emit::Emitter;
use crate::held_instances::{reached_access, InstanceAt, InstanceBlock};

/// When `path` starts by reaching a field of the instance a body runs on:
/// of the current instance through the instance parameter, of type `root`,
/// or of a program instance through the instance itself, as `init` reaches
/// it, running in no body. Gives the instance's type, that field, and the
/// projections after it; `None` for any other path.
pub(crate) fn body_instance_field<'p>(
    lowering: &Program,
    root: TypeId,
    path: &'p [Projection],
) -> Option<(TypeId, FieldIdx, &'p [Projection])> {
    match path {
        [Projection::Deref, Projection::Field(field), rest @ ..]
            if is_instance_parameter(lowering, root) =>
        {
            let (instance, _) = lowering.types().reference(root)?;
            Some((instance, *field, rest))
        }
        [Projection::Field(field), rest @ ..]
            if matches!(lowering.types().kind(root), Some(TypeKind::Program { .. })) =>
        {
            Some((root, *field, rest))
        }
        _ => None,
    }
}

/// The field `field` of an instance of `instance`, when the layout keeps a
/// slot for it while the instance's body runs.
pub(crate) fn stored_field(
    lowering: &Program,
    ctx: &CompileContext,
    instance: TypeId,
    field: FieldIdx,
) -> Option<Named> {
    let declared = lowering
        .types()
        .fields(instance)?
        .get(field.index() as usize)?;
    let named = crate::layout::pous::named_field(instance, field, declared);
    ctx.has_slot(&named).then_some(named)
}

/// Whether a variable of type `ty` is the instance parameter of a body, the
/// non-null reference to a program or function block through which the body
/// reaches its own fields. A `REF_TO` is nullable, and lowering binds no
/// other non-null reference yet, so no other variable is one.
fn is_instance_parameter(lowering: &Program, ty: TypeId) -> bool {
    let types = lowering.types();
    types.reference(ty).is_some_and(|(target, nullability)| {
        nullability == Nullability::NonNull
            && matches!(
                types.kind(target),
                Some(TypeKind::Program { .. } | TypeKind::FunctionBlock { .. })
            )
    })
}

/// Whether `ty` is a reference to a function block, the type of the
/// instance parameter of a function block's body or method.
pub(crate) fn is_block_reference(types: &TypeTable, ty: TypeId) -> bool {
    types.reference(ty).is_some_and(|(target, _)| {
        matches!(types.kind(target), Some(TypeKind::FunctionBlock { .. }))
    })
}

/// A field of the instance the body runs on: a function block's, which a
/// call copies into a slot of the block for the body, or the program's,
/// which is one of the program's variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BodyField {
    /// The slot that holds the field while the body runs.
    slot: VarIndex,
}

impl BodyField {
    /// The field `name` is, when it names a field of an instance that the
    /// layout keeps a slot for; `None` for a variable that is no field.
    pub(crate) fn of(ctx: &CompileContext, name: &Named) -> Option<Self> {
        match name.stored {
            Stored::Field(..) => ctx.var_index(name).ok().map(Self::in_slot),
            Stored::Var(_) => None,
        }
    }

    /// The field that the layout keeps in `slot` while the body runs.
    pub(crate) fn in_slot(slot: VarIndex) -> Self {
        Self { slot }
    }

    /// Pushes the value of the field, one slot, at the type `op_type`.
    pub(crate) fn emit_load(&self, emitter: &mut Emitter, op_type: OpType) {
        emit_load_var(emitter, self.slot, op_type);
    }

    /// Pops a value of the type `op_type` and stores it in the field, one
    /// slot.
    pub(crate) fn emit_store(&self, emitter: &mut Emitter, op_type: OpType) {
        emit_store_var(emitter, self.slot, op_type);
    }

    /// The reference to the field, as `REF` of it makes it: a variable
    /// reference to the slot, which every instance of the block shares.
    pub(crate) fn reference(&self) -> u64 {
        u64::from(self.slot.raw())
    }

    /// Pushes the instance the field holds: the data offset of its fields.
    pub(crate) fn emit_instance(&self, emitter: &mut Emitter) {
        emitter.emit_fb_load_instance(self.slot);
    }

    /// Pops the data offset of the instance, structure or array the field
    /// holds, and makes the field hold it: what `init` does, running in no
    /// body, before a store that reaches a place through the field as the
    /// block's body does.
    pub(crate) fn emit_hold(&self, emitter: &mut Emitter) {
        emitter.emit_store_var_i32(self.slot);
    }

    /// Copies the string the field holds into a temporary buffer, leaving
    /// the buffer's index on the stack. The string is the one element of
    /// the one-element array of strings `desc_index` describes.
    pub(crate) fn emit_load_string(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
        desc_index: u16,
    ) {
        emit_only_element(emitter, ctx);
        emitter.emit_str_load_array_elem(self.slot, desc_index);
    }

    /// Pops a temporary buffer's index and stores the string it holds in the
    /// string the field holds, the one element of the one-element array of
    /// strings `desc_index` describes.
    pub(crate) fn emit_store_string(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
        desc_index: u16,
    ) {
        emit_only_element(emitter, ctx);
        emitter.emit_str_store_array_elem(self.slot, desc_index);
    }
}

/// Pushes the flat index of the one element of a one-element array: 0.
pub(crate) fn emit_only_element(emitter: &mut Emitter, ctx: &mut CompileContext) {
    let zero = ctx.add_i32_constant(0);
    emitter.emit_load_const_i32(zero);
}

/// A field of an instance that is on the stack, as the data offset of its
/// fields: any instance but the one the body runs on.
///
/// Each method says what it takes from the stack and leaves on it. The
/// instance is pushed by whoever names it ([`FieldOf`], a copy of an
/// instance, a call, a store at a data offset known when it compiles).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InstanceField {
    /// The field's index, which `FB_LOAD_PARAM` and `FB_STORE_PARAM` name
    /// it by.
    index: FbFieldIndex,
}

impl InstanceField {
    /// The field at `index` of an instance, one slot for each index.
    pub(crate) fn at(index: FbFieldIndex) -> Self {
        Self { index }
    }

    /// The field `field` of an instance of `block`; `None` for a field the
    /// instance does not keep.
    pub(crate) fn of(block: &InstanceBlock<'_>, field: FieldIdx) -> Option<Self> {
        block.field_indices.get(&field).copied().map(Self::at)
    }

    /// `[instance] → [value]`: the value of the field, one slot.
    pub(crate) fn emit_load(&self, emitter: &mut Emitter) {
        self.emit_load_keeping(emitter);
        emitter.emit_swap();
        emitter.emit_pop();
    }

    /// `[instance] → [instance, value]`: the value of the field, one slot,
    /// above its instance.
    pub(crate) fn emit_load_keeping(&self, emitter: &mut Emitter) {
        emitter.emit_fb_load_param(self.index);
    }

    /// `[instance, value] → []`: stores the value in the field, one slot.
    pub(crate) fn emit_store(&self, emitter: &mut Emitter) {
        self.emit_store_keeping(emitter);
        emitter.emit_pop();
    }

    /// `[instance, value] → [instance]`: stores the value in the field, one
    /// slot, and keeps its instance for the next field.
    pub(crate) fn emit_store_keeping(&self, emitter: &mut Emitter) {
        emitter.emit_fb_store_param(self.index);
    }

    /// `[value, instance] → []`: stores the value beneath the instance in
    /// the field, one slot.
    pub(crate) fn emit_store_beneath(&self, emitter: &mut Emitter) {
        emitter.emit_swap();
        self.emit_store(emitter);
    }

    /// `[instance] → [held]`: the data offset of the string, structure,
    /// array or instance the field holds.
    pub(crate) fn emit_held(&self, emitter: &mut Emitter) {
        self.emit_held_keeping(emitter);
        emitter.emit_swap();
        emitter.emit_pop();
    }

    /// `[instance] → [instance, held]`: the data offset of the string,
    /// structure, array or instance the field holds, above its instance.
    pub(crate) fn emit_held_keeping(&self, emitter: &mut Emitter) {
        emitter.emit_fb_load_param(self.index);
    }

    /// `[instance, held] → []`: makes the field hold the string, structure,
    /// array or instance at the data offset `held`, which the setup of an
    /// instance does for each such field.
    pub(crate) fn emit_hold(&self, emitter: &mut Emitter) {
        emitter.emit_fb_store_param(self.index);
        emitter.emit_pop();
    }
}

/// A field of another instance, with what pushes the instance: `timer.Q`,
/// `timers[i].Q`, or `ob.x` in the body of the block whose field `ob` holds
/// an instance.
pub(crate) struct FieldOf<S> {
    instance: InstanceAt<S>,
    field: InstanceField,
}

impl<S: Clone> FieldOf<S> {
    /// The field of a function block instance that `structured` names, and
    /// the type it is declared with, or `None` when its record is not an
    /// instance this backend reaches ([`reached_access`]). A field the
    /// instance does not keep is not implemented.
    pub(crate) fn resolve(
        ctx: &CompileContext,
        structured: &Field<S>,
    ) -> Result<Option<(Self, Option<VarTypeInfo>)>, Diagnostic> {
        let field = &structured.field;
        let Some(instance) = reached_access(ctx, &structured.record) else {
            return Ok(None);
        };
        let block = instance.block;
        let of_instance = InstanceField::of(&block, structured.idx).ok_or_else(|| {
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
        Ok(Some((
            FieldOf {
                instance: instance.at,
                field: of_instance,
            },
            type_info,
        )))
    }
}

impl<S: Subscript> FieldOf<S> {
    /// Pushes the value of the field, one slot.
    pub(crate) fn emit_load(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        self.instance.emit_load(emitter, ctx)?;
        self.field.emit_load(emitter);
        Ok(())
    }

    /// Pushes the data offset of the string, structure or array the field
    /// holds.
    pub(crate) fn emit_held(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        self.instance.emit_load(emitter, ctx)?;
        self.field.emit_held(emitter);
        Ok(())
    }

    /// Stores in the field, one slot, the value `push` leaves on the stack.
    /// The instance is pushed first, beneath the value.
    pub(crate) fn emit_assign(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
        push: impl FnOnce(&mut Emitter, &mut CompileContext) -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic> {
        self.instance.emit_load(emitter, ctx)?;
        push(emitter, ctx)?;
        self.field.emit_store(emitter);
        Ok(())
    }

    /// Pops a value and stores it in the field, one slot.
    pub(crate) fn emit_store(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
    ) -> Result<(), Diagnostic> {
        self.instance.emit_load(emitter, ctx)?;
        self.field.emit_store_beneath(emitter);
        Ok(())
    }

    /// Loads the value of the field, one slot, lets `modify` replace it on
    /// the stack, and stores the result. The instance is pushed once, so
    /// its subscripts are evaluated once.
    pub(crate) fn emit_update(
        &self,
        emitter: &mut Emitter,
        ctx: &mut CompileContext,
        modify: impl FnOnce(&mut Emitter, &mut CompileContext) -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic> {
        self.instance.emit_load(emitter, ctx)?;
        self.field.emit_load_keeping(emitter);
        modify(emitter, ctx)?;
        self.field.emit_store(emitter);
        Ok(())
    }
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

#[cfg(test)]
mod tests {
    use ironplc_container::opcode;

    use super::*;
    use crate::compile::{OpWidth, Signedness};

    /// The bytecode `emit` emits.
    fn emitted(emit: impl FnOnce(&mut Emitter)) -> Vec<u8> {
        let mut emitter = Emitter::new();
        emit(&mut emitter);
        emitter.bytecode().unwrap().to_vec()
    }

    /// An emitter with `depth` values on its stack, for a sequence that
    /// takes them.
    fn with_stack(depth: usize, emit: impl FnOnce(&mut Emitter)) -> Vec<u8> {
        let mut ctx = CompileContext::new();
        let zero = ctx.add_i32_constant(0);
        let mut prefix = Emitter::new();
        let mut emitter = Emitter::new();
        for _ in 0..depth {
            prefix.emit_load_const_i32(zero);
            emitter.emit_load_const_i32(zero);
        }
        emit(&mut emitter);
        let prefix = prefix.bytecode().unwrap().len();
        emitter.bytecode().unwrap()[prefix..].to_vec()
    }

    #[test]
    fn body_field_emit_load_when_32_bit_then_load_var_of_its_slot() {
        let field = BodyField::in_slot(VarIndex::new(7));

        let code = emitted(|emitter| field.emit_load(emitter, (OpWidth::W32, Signedness::Signed)));

        assert_eq!(code, [opcode::LOAD_VAR_I32, 7, 0]);
    }

    #[test]
    fn body_field_emit_store_when_64_bit_then_store_var_of_its_slot() {
        let field = BodyField::in_slot(VarIndex::new(7));

        let code = with_stack(1, |emitter| {
            field.emit_store(emitter, (OpWidth::W64, Signedness::Signed))
        });

        assert_eq!(code, [opcode::STORE_VAR_I64, 7, 0]);
    }

    #[test]
    fn body_field_reference_when_made_then_names_its_slot() {
        assert_eq!(BodyField::in_slot(VarIndex::new(7)).reference(), 7);
    }

    #[test]
    fn body_field_emit_instance_when_field_holds_instance_then_fb_load_instance() {
        let field = BodyField::in_slot(VarIndex::new(7));

        let code = emitted(|emitter| field.emit_instance(emitter));

        assert_eq!(code, [opcode::FB_LOAD_INSTANCE, 7, 0]);
    }

    #[test]
    fn body_field_emit_hold_when_offset_on_stack_then_stored_in_its_slot() {
        let field = BodyField::in_slot(VarIndex::new(7));

        let code = with_stack(1, |emitter| field.emit_hold(emitter));

        assert_eq!(code, [opcode::STORE_VAR_I32, 7, 0]);
    }

    #[test]
    fn body_field_emit_load_string_when_field_holds_string_then_first_element_of_its_slot() {
        let field = BodyField::in_slot(VarIndex::new(7));
        let mut ctx = CompileContext::new();
        let mut emitter = Emitter::new();

        field.emit_load_string(&mut emitter, &mut ctx, 3);

        assert_eq!(
            emitter.bytecode().unwrap(),
            [
                opcode::LOAD_CONST_I32,
                0,
                0,
                opcode::STR_LOAD_ARRAY_ELEM,
                7,
                0,
                3,
                0
            ]
        );
    }

    #[test]
    fn body_field_emit_store_string_when_field_holds_string_then_first_element_of_its_slot() {
        let field = BodyField::in_slot(VarIndex::new(7));
        let mut ctx = CompileContext::new();
        let buffer = ctx.add_i32_constant(0);
        let mut emitter = Emitter::new();
        emitter.emit_load_const_i32(buffer);
        let mut expected = Emitter::new();
        expected.emit_load_const_i32(buffer);
        expected.emit_load_const_i32(buffer);
        expected.emit_str_store_array_elem(VarIndex::new(7), 3);

        field.emit_store_string(&mut emitter, &mut ctx, 3);

        assert_eq!(emitter.bytecode().unwrap(), expected.bytecode().unwrap());
    }

    #[test]
    fn body_field_of_when_name_is_field_with_slot_then_field() {
        let mut ctx = CompileContext::new();
        let name = crate::access::test_variable("x");
        ctx.variables
            .insert(ctx.scope, name.stored, VarIndex::new(4));

        assert_eq!(
            BodyField::of(&ctx, &name),
            Some(BodyField::in_slot(VarIndex::new(4)))
        );
    }

    #[test]
    fn body_field_of_when_field_has_no_slot_then_none() {
        let ctx = CompileContext::new();
        let name = crate::access::test_variable("x");

        assert_eq!(BodyField::of(&ctx, &name), None);
    }

    #[test]
    fn instance_field_emit_load_when_instance_on_stack_then_value_replaces_it() {
        let code = with_stack(1, |emitter| InstanceField::at(2).emit_load(emitter));

        assert_eq!(code, [opcode::FB_LOAD_PARAM, 2, opcode::SWAP, opcode::POP]);
    }

    #[test]
    fn instance_field_emit_load_keeping_when_instance_on_stack_then_value_above_it() {
        let code = with_stack(1, |emitter| InstanceField::at(2).emit_load_keeping(emitter));

        assert_eq!(code, [opcode::FB_LOAD_PARAM, 2]);
    }

    #[test]
    fn instance_field_emit_store_when_value_above_instance_then_stored_and_instance_popped() {
        let code = with_stack(2, |emitter| InstanceField::at(2).emit_store(emitter));

        assert_eq!(code, [opcode::FB_STORE_PARAM, 2, opcode::POP]);
    }

    #[test]
    fn instance_field_emit_store_keeping_when_value_above_instance_then_instance_kept() {
        let code = with_stack(2, |emitter| {
            InstanceField::at(2).emit_store_keeping(emitter)
        });

        assert_eq!(code, [opcode::FB_STORE_PARAM, 2]);
    }

    #[test]
    fn instance_field_emit_store_beneath_when_instance_above_value_then_swapped_first() {
        let code = with_stack(2, |emitter| {
            InstanceField::at(2).emit_store_beneath(emitter)
        });

        assert_eq!(code, [opcode::SWAP, opcode::FB_STORE_PARAM, 2, opcode::POP]);
    }

    #[test]
    fn instance_field_emit_held_when_instance_on_stack_then_offset_replaces_it() {
        let code = with_stack(1, |emitter| InstanceField::at(2).emit_held(emitter));

        assert_eq!(code, [opcode::FB_LOAD_PARAM, 2, opcode::SWAP, opcode::POP]);
    }

    #[test]
    fn instance_field_emit_held_keeping_when_instance_on_stack_then_offset_above_it() {
        let code = with_stack(1, |emitter| InstanceField::at(2).emit_held_keeping(emitter));

        assert_eq!(code, [opcode::FB_LOAD_PARAM, 2]);
    }

    #[test]
    fn instance_field_emit_hold_when_offset_above_instance_then_stored_and_instance_popped() {
        let code = with_stack(2, |emitter| InstanceField::at(2).emit_hold(emitter));

        assert_eq!(code, [opcode::FB_STORE_PARAM, 2, opcode::POP]);
    }

    #[test]
    fn instance_field_of_when_block_keeps_field_then_its_index() {
        let Stored::Field(_, field) = crate::access::test_variable("x").stored else {
            unreachable!("a program's variable is a field of its instance")
        };
        let indices = std::collections::HashMap::from([(field, 5)]);
        let types = std::collections::HashMap::new();
        let block = InstanceBlock {
            type_id: ironplc_container::FbTypeId::default(),
            field_indices: &indices,
            field_types: &types,
        };

        assert_eq!(InstanceField::of(&block, field), Some(InstanceField::at(5)));
    }

    #[test]
    fn instance_field_of_when_block_does_not_keep_field_then_none() {
        let Stored::Field(_, field) = crate::access::test_variable("x").stored else {
            unreachable!("a program's variable is a field of its instance")
        };
        let indices = std::collections::HashMap::new();
        let types = std::collections::HashMap::new();
        let block = InstanceBlock {
            type_id: ironplc_container::FbTypeId::default(),
            field_indices: &indices,
            field_types: &types,
        };

        assert_eq!(InstanceField::of(&block, field), None);
    }
}
