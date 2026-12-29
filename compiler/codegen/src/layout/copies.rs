//! The layout of a copy of a method that a function block inherits
//! (REQ-LOW-codegen-222).
//!
//! A body of a block reaches the block's fields in the block's copy slots,
//! and the VM lets it reach no slot outside the block's run of the variable
//! table. A method the block inherits keeps its own variables, and reaches
//! its fields, in the run of the block that declares it. So a call on the
//! instance a block's body runs on, of a method another block declares,
//! calls the block's own copy of that method: its body, compiled against
//! the slots of the block that inherits it.
//!
//! The copy's variables take slots of their own, laid out as the method's
//! are, after the block's own methods and earlier copies; each of its
//! strings takes a run of the data region of its own. A field of the
//! method's block is the field the inheriting block's copy slot at the same
//! position holds: a block's copy slots begin with those of the block it
//! extends, in that block's order. The copy reaches it as the inheriting
//! block's body does, whatever it holds: an array, a structure, a string or
//! an instance is reached through the field's copy slot, and only the
//! inheriting block's is within the copy's reach. For the same reason the
//! copy takes a scratch slot of its own where its method takes one.
//!
//! A copy is laid out only for a method whose variables and result are each
//! an elementary value or a string, which a slot or a run of the data
//! region holds; a call of any other inherited method on the instance the
//! calling body runs on is not supported yet (P9999).

use ironplc_container::{FunctionId, VarIndex};
use ironplc_ir::lowered::{PouId, Program, Section, TypeKind, VarId};

use super::calls::Calling;
use super::declarations::{held, held_type, loaded_at, Layout};
use super::names::ScopeId;
use super::pous::{copy_slots, frame, instance_type, named, named_field};
use super::region::Region;
use super::{MethodCopy, MethodLayout, Relocation};
use crate::access::Stored;
use crate::compile::{UserMethodInfo, DEFAULT_OP_TYPE};

impl Layout {
    /// Lays out, from the slot `next`, the copy of the method `method` that
    /// the block `block` inherits, whose function id is `function_id`.
    /// Gives the copy's layout, what a call of it needs, and the slot after
    /// its own; `None` within when the copy is not laid out, as the method
    /// has a variable of another kind.
    pub(super) fn copy(
        &mut self,
        region: &mut Region<'_>,
        lowering: &Program,
        block: PouId,
        function_id: FunctionId,
        method: PouId,
        next: VarIndex,
    ) -> Option<Option<(MethodLayout, UserMethodInfo, VarIndex)>> {
        let frame = frame(lowering, method)?;
        let copied = frame
            .variables
            .iter()
            .chain(frame.result.as_ref())
            .all(|var| is_copied(lowering, *var));
        if !copied {
            return Some(None);
        }
        let types = lowering.types();
        let mut relocation = Relocation::default();
        let param_var_off = next;
        let mut current = next;
        let mut calling = Calling::default();
        for var in frame.variables {
            let section = lowering.variables().get(var)?.section();
            let string = match types.kind(held(lowering, var)?) {
                Some(TypeKind::String(shape)) => {
                    let string = region.string(*shape)?;
                    relocation.strings.insert(Stored::Var(var), string.clone());
                    Some(string)
                }
                _ => None,
            };
            calling.add(section, var, current, string);
            self.debug.local(
                types,
                current,
                function_id,
                Some(section),
                &named(lowering, var)?.name,
                held(lowering, var)?,
            );
            relocation.slots.insert(
                Stored::Var(var),
                self.counter.slot(usize::from(current.raw())),
            );
            current = self.counter.after(current);
        }
        let has_return_value = frame.result.is_some();
        let return_var_index = current;
        let mut return_op_type = DEFAULT_OP_TYPE;
        if let Some(result) = frame.result {
            return_op_type = loaded_at(held_type(lowering, result));
            self.debug.result(
                types,
                current,
                function_id,
                &named(lowering, result)?.name,
                held(lowering, result)?,
            );
            relocation.slots.insert(Stored::Var(result), current);
        }
        current = self.counter.after(current);
        (relocation.region_scratch, current) = self.copy_region_scratch(current);
        // Each field of the method's block is the field of the inheriting
        // block whose copy slot is at the same position.
        let declaring = lowering.pous().method_of(method)?;
        let (declaring_type, block_type) = (
            instance_type(types, declaring)?,
            instance_type(types, block)?,
        );
        let inherited = copy_slots(lowering, declaring)?;
        let own = copy_slots(lowering, block)?;
        for ((from_idx, from), (to_idx, to)) in inherited.into_iter().zip(own) {
            relocation.fields.insert(
                named_field(declaring_type, from_idx, from).stored,
                named_field(block_type, to_idx, to).stored,
            );
        }
        let info = UserMethodInfo {
            function_id,
            param_var_off: param_var_off.raw(),
            num_params: u16::try_from(calling.params.len()).ok()?,
            params: calling.params,
            has_return_value,
            outputs: calling.outputs,
            string_outputs: calling.string_outputs,
        };
        let layout = MethodLayout {
            function_id,
            scope: ScopeId::Pou(method),
            // The block's frames span its whole run, which the caller sets.
            num_locals: 0,
            num_params: info.num_params,
            return_var_index,
            return_op_type,
            has_return_value,
            copy: Some(MethodCopy { block, relocation }),
        };
        Some(Some((layout, info, current)))
    }
}

/// Whether a copy keeps the variable `var` of a method: an input, output,
/// local or result that is an elementary value, which a slot holds, or a
/// string, which a run of the data region holds.
fn is_copied(lowering: &Program, var: VarId) -> bool {
    let Some(variable) = lowering.variables().get(var) else {
        return false;
    };
    let section_copied = matches!(
        variable.section(),
        Section::Input | Section::Output | Section::Local | Section::Temporary | Section::Internal
    );
    let Some(ty) = held(lowering, var) else {
        return false;
    };
    let type_copied = matches!(
        lowering.types().kind(ty),
        Some(
            TypeKind::Bool
                | TypeKind::Integer { .. }
                | TypeKind::BitString { .. }
                | TypeKind::Real { .. }
                | TypeKind::Temporal { .. }
                | TypeKind::Enumeration { .. }
                | TypeKind::Subrange { .. }
                | TypeKind::String(_)
        )
    );
    section_copied && type_copied
}
