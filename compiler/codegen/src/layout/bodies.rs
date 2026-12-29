//! Where each user function's, function block's and method's variables are,
//! which their bodies are compiled against: the layout built from the
//! lowered declarations gives one for each body ([`super::declarations`]).

use std::collections::HashMap;

use ironplc_container::{FunctionId, VarIndex};
use ironplc_ir::lowered::PouId;

use super::names::ScopeId;
use crate::access::Stored;
use crate::compile::{OpType, StringReturnInfo, StringVarInfo};

/// Where a user function's variables are, which its body is compiled
/// against.
pub(crate) struct FunctionLayout {
    /// The function's id in the container.
    pub(crate) function_id: FunctionId,
    /// The scope the function's variables are recorded under, which its
    /// body is compiled in.
    pub(crate) scope: ScopeId,
    /// How many slots the function's run takes.
    pub(crate) num_locals: u16,
    /// How many of them, at its start, hold the function's parameters.
    pub(crate) num_params: u16,
    /// The function's result, or `None` for a function declared without a
    /// return type, which has none.
    pub(crate) result: Option<FunctionReturn>,
    /// Where in the data region the result is, when it is a string.
    pub(crate) return_string_info: Option<StringReturnInfo>,
}

/// Where a function's result is, and how it is loaded.
pub(crate) struct FunctionReturn {
    /// The slot of the function's result.
    pub(crate) var_index: VarIndex,
    /// The type the result is loaded at: the declared return type, a
    /// subrange at its base type. A string or structure result lives in the
    /// data region, and its slot holds a data offset at the default type.
    pub(crate) op_type: OpType,
}

/// Where a user function block's copy slots, its `VAR_TEMP` and its
/// methods' variables are, which their bodies are compiled against.
pub(crate) struct BlockLayout {
    /// The block body's id in the container.
    pub(crate) function_id: FunctionId,
    /// The scope the block's copy slots and `VAR_TEMP` are recorded under,
    /// which its body is compiled in.
    pub(crate) scope: ScopeId,
    /// How many slots the VM's frame for the block's body spans: a copy
    /// slot for each field, then a slot for each `VAR_TEMP`.
    pub(crate) num_locals: u16,
    /// The layout of each of the block's methods, in declaration order.
    pub(crate) methods: Vec<MethodLayout>,
}

/// Where a method's variables are, which its body is compiled against.
pub(crate) struct MethodLayout {
    /// The method's id in the container.
    pub(crate) function_id: FunctionId,
    /// The scope the method's variables are recorded under, which its body
    /// is compiled in.
    pub(crate) scope: ScopeId,
    /// The slots the VM's frame for the method spans, from the first of
    /// its block's copy slots through the method's result: the copy slots,
    /// the block's `VAR_TEMP`, the earlier methods' slots and the method's
    /// own.
    pub(crate) num_locals: u16,
    /// How many input parameters the method takes.
    pub(crate) num_params: u16,
    /// The slot of the method's result, which a method without a return
    /// type has too.
    pub(crate) return_var_index: VarIndex,
    /// The type the result is loaded at.
    pub(crate) return_op_type: OpType,
    /// Whether the method declares a return type.
    pub(crate) has_return_value: bool,
    /// For a copy of a method a function block inherits, the block it runs
    /// for and where its variables are; `None` for a block's own method.
    pub(crate) copy: Option<MethodCopy>,
}

impl MethodLayout {
    /// The block a copy of an inherited method runs for; `None` for a
    /// block's own method.
    pub(crate) fn copy_for(&self) -> Option<PouId> {
        self.copy.as_ref().map(|copy| copy.block)
    }
}

/// A copy of a method that the function block `block` inherits, compiled
/// from the method's lowered body against the block's slots
/// (REQ-LOW-codegen-222).
pub(crate) struct MethodCopy {
    /// The block the copy runs for, whose instance it runs on.
    pub(crate) block: PouId,
    /// Where the copy keeps what the method's body names, in place of
    /// where the method keeps it.
    pub(crate) relocation: Relocation,
}

/// Where a copy of an inherited method keeps what the method's body names.
#[derive(Default)]
pub(crate) struct Relocation {
    /// The slot of each of the copy's own variables and of its result.
    pub(crate) slots: HashMap<Stored, VarIndex>,
    /// The run of the data region of each of the copy's own strings.
    pub(crate) strings: HashMap<Stored, StringVarInfo>,
    /// Each field of the method's block, as the field of the block the copy
    /// runs for that holds it. Whatever the layout keeps for a field, the
    /// copy reaches as it keeps it for that block's field: its copy slot,
    /// and how the array, structure, string or instance it holds is reached.
    pub(crate) fields: HashMap<Stored, Stored>,
    /// The copy's own slot for the data offset of the structure, array or
    /// string a field of an instance holds, when every scope takes one
    /// (`field_storage.rs`). The method's is in the run of the method's
    /// block.
    pub(crate) region_scratch: Option<VarIndex>,
}
