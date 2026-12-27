//! Low-level bytecode emitter.
//!
//! Provides a builder that appends opcodes and operands to a byte buffer.

use std::collections::HashSet;

use ironplc_container::opcode;
use ironplc_container::{
    CharWidth, FbTypeId, FunctionId, SourceColumn, SourceFileId, SourceLine, ValueForm, VarIndex,
};
use ironplc_ir::Diagnostic;

use crate::optimize::OffsetMap;

/// A bytecode-offset → source-location entry recorded by the [`Emitter`].
///
/// The Emitter does not know its own `FunctionId`; the codegen driver pairs
/// each entry with the appropriate `FunctionId` when handing them to the
/// container builder to produce
/// [`ironplc_container::LineMapEntry`](ironplc_container::LineMapEntry)
/// values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmittedLineMapEntry {
    /// Offset within the emitted bytecode of the instruction this entry
    /// describes.
    pub bytecode_offset: u16,
    /// Index into the SOURCE_FILE_TABLE that the codegen driver passes
    /// to the container builder. The driver is responsible for assigning
    /// stable indices; the emitter just records what it's told.
    pub file_id: SourceFileId,
    /// Source line number.
    pub source_line: SourceLine,
    /// Source column number.
    pub source_column: SourceColumn,
}

/// An opaque forward reference to a bytecode position, used for jump targets.
#[derive(Clone, Copy)]
pub struct Label(usize);

/// Byte position of the branch operand within a `JMP`/`JMP_IF_NOT`
/// instruction: straight after the opcode.
const JMP_OPERAND_DELTA: usize = 1;

/// Byte position of the branch operand within a `CMP_BR_*` instruction:
/// after the opcode, the cmp_op byte, the variable index and the pool index.
const CMP_BR_OPERAND_DELTA: usize = 6;

/// A pending jump that needs to be patched once the target label is bound.
struct PendingPatch {
    /// Start of the instruction carrying the jump operand. Held rather than
    /// the operand's own position because only instruction starts survive
    /// the optimizer's old→new offset map.
    instruction_offset: usize,
    /// Where the i16 operand sits within that instruction.
    operand_delta: usize,
    /// The label this jump targets.
    label: Label,
}

impl PendingPatch {
    /// Position of the i16 operand in the bytecode buffer.
    fn patch_offset(&self) -> usize {
        self.instruction_offset + self.operand_delta
    }
}

/// The emitter's bytecode before its jump operands have been patched,
/// together with the positions those jumps will land on.
///
/// This is what the peephole optimizer consumes. Handing it the offsets
/// symbolically — rather than making it recover them from encoded branch
/// operands — is what keeps knowledge of the branch instruction encoding out
/// of `optimize/` entirely.
pub(crate) struct UnpatchedCode<'a> {
    /// The emitted bytes. Every branch operand is still a placeholder.
    pub(crate) bytecode: &'a [u8],
    /// Bound label positions referenced by at least one pending jump. These
    /// are the offsets the optimizer must not remove or rewrite.
    pub(crate) jump_targets: HashSet<usize>,
}

/// Accumulates bytecode instructions.
pub struct Emitter {
    bytecode: Vec<u8>,
    max_stack_depth: u16,
    current_stack_depth: u16,
    /// Temporary string buffers live at the current point of emission,
    /// and the most that were ever live at once. Tracked here, beside the
    /// opcode that allocates or consumes one, so the container header's
    /// pool size cannot drift from the bytecode that draws on the pool.
    ///
    /// A buffer is allocated by the opcodes that push a `buf_idx`
    /// (`LOAD_CONST_STR`, `STR_LOAD_VAR`, the string functions that
    /// produce a result) and released by the opcodes that consume one
    /// (`STR_STORE_VAR` and the string array stores), matching the VM's
    /// allocator. So this is the count of buffers simultaneously live,
    /// not the number of string operations: a string operation in a loop
    /// allocates and releases one buffer per iteration and contributes 1.
    max_temp_depth: u16,
    current_temp_depth: u16,
    /// Bound positions for each label (None if not yet bound).
    labels: Vec<Option<usize>>,
    /// Jump operands that need backpatching.
    patches: Vec<PendingPatch>,
    /// Tracks the last emitted load for consecutive-load DUP optimization.
    last_load: Option<LastLoad>,
    /// Tracks the last emitted store for the store-load DUP optimization.
    last_store: Option<LastStore>,
    /// Source position to associate with subsequently emitted opcodes. When
    /// `Some`, the next opcode that adds bytes to `bytecode` records a
    /// line_map entry at its offset (subject to dedup against the last
    /// recorded position).
    current_position: Option<(SourceFileId, SourceLine, SourceColumn)>,
    /// Recorded `(bytecode_offset, file_id, source_line, source_column)`
    /// entries in emission order — therefore monotonically non-decreasing
    /// in offset.
    line_map: Vec<EmittedLineMapEntry>,
}

/// Records the last emitted load instruction for DUP optimization.
/// When two consecutive identical loads are emitted, the second is
/// replaced with a cheaper DUP instruction (1 byte vs 3 bytes).
#[derive(Clone, PartialEq)]
struct LastLoad {
    /// The opcode byte (e.g. LOAD_VAR_I32, LOAD_CONST_I32).
    opcode: u8,
    /// The 2-byte operand (little-endian).
    operand: [u8; 2],
}

/// Records the last emitted store-variable instruction for the store-load
/// DUP optimization. When the next emission is a matching LOAD_VAR, the
/// emitter retroactively inserts a DUP before the STORE and skips the LOAD.
#[derive(Clone)]
struct LastStore {
    /// Byte offset of the STORE_VAR opcode in the bytecode buffer.
    position: usize,
    /// The STORE_VAR opcode byte (e.g. STORE_VAR_I32).
    opcode: u8,
    /// The 2-byte operand (little-endian).
    operand: [u8; 2],
}

/// Emit a no-operand instruction that pushes one value.
macro_rules! emit_push_op {
    ($name:ident, $opcode:expr) => {
        pub fn $name(&mut self) {
            self.emit_opcode($opcode);
            self.push_stack(1);
        }
    };
}

/// Emit an instruction with a u16 operand that pushes one value.
/// Uses DUP optimization when the same load is emitted consecutively.
macro_rules! emit_load_u16 {
    ($name:ident, $opcode:expr) => {
        pub fn $name(&mut self, index: u16) {
            self.emit_load_with_dup_check($opcode, index.to_le_bytes());
        }
    };
}

/// Emit a variable load instruction with a VarIndex operand that pushes one value.
/// Uses DUP optimization when the same load is emitted consecutively.
macro_rules! emit_load_var_index {
    ($name:ident, $opcode:expr) => {
        pub fn $name(&mut self, index: VarIndex) {
            self.emit_load_with_dup_check($opcode, index.to_le_bytes());
        }
    };
}

/// Emit a variable store instruction with a VarIndex operand that pops one value.
/// Records the store in `last_store` so a following matching LOAD_VAR can be
/// optimized into a DUP inserted before the STORE.
macro_rules! emit_store_var_index {
    ($name:ident, $opcode:expr) => {
        pub fn $name(&mut self, index: VarIndex) {
            self.emit_store_with_tracking($opcode, index.to_le_bytes());
        }
    };
}

/// Emit a no-operand binary op (pops two, pushes one = net pop 1).
macro_rules! emit_binop {
    ($name:ident, $opcode:expr) => {
        pub fn $name(&mut self) {
            self.emit_opcode($opcode);
            self.pop_stack(1);
        }
    };
}

/// Emit a no-operand unary op (pops one, pushes one = no stack change).
macro_rules! emit_unaryop {
    ($name:ident, $opcode:expr) => {
        pub fn $name(&mut self) {
            self.emit_opcode($opcode);
        }
    };
}

impl Emitter {
    pub fn new() -> Self {
        Emitter {
            bytecode: Vec::new(),
            max_stack_depth: 0,
            current_stack_depth: 0,
            max_temp_depth: 0,
            current_temp_depth: 0,
            labels: Vec::new(),
            patches: Vec::new(),
            last_load: None,
            last_store: None,
            current_position: None,
            line_map: Vec::new(),
        }
    }

    // Source-map recording. `compile_stmt::record_position` sets a position
    // per statement, `compile.rs` carries the entries through the
    // optimizer's offset remapping into the container's LINE_MAP (tag 1), and
    // `codegen/tests/it/end_to_end_debug_line_map.rs` asserts the result
    // against real source. See `specs/design/debugger-support.md`
    // §"Source Position Tracking".

    /// Sets the source position to associate with subsequently emitted
    /// opcodes. Each new opcode that actually pushes bytes records an
    /// entry at its offset, deduplicated against the previous entry so
    /// runs of instructions sharing a position produce a single entry.
    ///
    /// `file_id` indexes the SOURCE_FILE_TABLE that the codegen driver
    /// supplies to the container builder. Lines and columns follow the
    /// [`ironplc_container::LineMapEntry`] convention: 1-based, with
    /// `0` reserved for "unknown" column.
    #[allow(dead_code)]
    pub fn set_source_position(
        &mut self,
        file_id: SourceFileId,
        line: SourceLine,
        column: SourceColumn,
    ) {
        self.current_position = Some((file_id, line, column));
    }

    /// Clears the current source position. Subsequent opcodes will not
    /// produce line_map entries until [`Self::set_source_position`] is
    /// called again.
    #[allow(dead_code)]
    pub fn clear_source_position(&mut self) {
        self.current_position = None;
    }

    /// Takes ownership of the recorded line_map entries, leaving the
    /// Emitter's internal vec empty. Entries are returned in emission
    /// order (which is sorted by `bytecode_offset`).
    #[allow(dead_code)]
    pub fn take_line_map(&mut self) -> Vec<EmittedLineMapEntry> {
        core::mem::take(&mut self.line_map)
    }

    /// Records a line_map entry for the next opcode about to be appended
    /// to `bytecode`, when a current source position is set and differs
    /// from the previously recorded entry's `(line, column)`. Call this
    /// immediately before pushing the opcode byte; the recorded offset is
    /// the current `bytecode.len()`.
    fn record_position_for_next_opcode(&mut self) {
        let Some((file_id, line, column)) = self.current_position else {
            return;
        };
        if let Some(last) = self.line_map.last() {
            if last.file_id == file_id && last.source_line == line && last.source_column == column {
                return;
            }
        }
        self.line_map.push(EmittedLineMapEntry {
            bytecode_offset: self.bytecode.len() as u16,
            file_id,
            source_line: line,
            source_column: column,
        });
    }

    /// Pushes an opcode byte and invalidates both DUP trackers.
    ///
    /// Every non-load, non-store emission goes through this method, so the
    /// peephole trackers are automatically cleared without needing explicit
    /// calls at each site. The load path (`emit_load_with_dup_check`) and
    /// the store path (`emit_store_with_tracking`) bypass this to manage
    /// the trackers themselves.
    fn emit_opcode(&mut self, op: u8) {
        self.record_position_for_next_opcode();
        self.bytecode.push(op);
        self.last_load = None;
        self.last_store = None;
    }

    /// Checks peephole opportunities before emitting a load:
    ///
    /// 1. **Consecutive identical load:** if the previous instruction was
    ///    an identical load, emit a 1-byte DUP instead of the 3-byte load.
    /// 2. **Store-load pair:** if the previous instruction was a matching
    ///    STORE_VAR (same width, same operand), retroactively insert a DUP
    ///    before the STORE and skip this load entirely. This eliminates
    ///    the redundant round-trip through the variable table.
    ///
    /// If neither applies, the load is emitted normally and recorded for
    /// future checks.
    fn emit_load_with_dup_check(&mut self, op: u8, operand: [u8; 2]) {
        // Case 1: consecutive identical load.
        let candidate = LastLoad {
            opcode: op,
            operand,
        };
        if self.last_load.as_ref() == Some(&candidate) {
            self.emit_opcode(opcode::DUP);
            self.push_stack(1);
            self.last_load = None;
            return;
        }

        // Case 2: store-load pair (STORE_VAR N; LOAD_VAR N of same width).
        if let Some(store) = &self.last_store {
            if Self::load_matches_store(op, store.opcode) && store.operand == operand {
                // Retroactively insert DUP before the STORE. This is safe
                // because `last_store` is cleared by any intervening
                // emission or label bind, so the STORE is guaranteed to be
                // the most recently emitted bytes and no patches or labels
                // reference positions at or after the STORE.
                let store_pos = store.position;
                self.bytecode.insert(store_pos, opcode::DUP);
                // The DUP;STORE sequence has the same net stack effect as
                // the original LOAD (+1), so advance current_stack_depth
                // as if the LOAD had been emitted. The runtime peak at the
                // DUP is one slot above that value.
                self.push_stack(1);
                let dup_peak = self.current_stack_depth.saturating_add(1);
                if dup_peak > self.max_stack_depth {
                    self.max_stack_depth = dup_peak;
                }
                self.last_load = None;
                self.last_store = None;
                return;
            }
        }

        // Default: emit the load normally.
        self.record_position_for_next_opcode();
        self.bytecode.push(op);
        self.bytecode.extend_from_slice(&operand);
        self.push_stack(1);
        self.last_load = Some(candidate);
        self.last_store = None;
    }

    /// Emits a STORE_VAR instruction and records it for the store-load DUP
    /// optimization. Bypasses `emit_opcode` so `last_store` is set rather
    /// than cleared.
    fn emit_store_with_tracking(&mut self, op: u8, operand: [u8; 2]) {
        self.record_position_for_next_opcode();
        let position = self.bytecode.len();
        self.bytecode.push(op);
        self.bytecode.extend_from_slice(&operand);
        self.pop_stack(1);
        self.last_load = None;
        self.last_store = Some(LastStore {
            position,
            opcode: op,
            operand,
        });
    }

    /// Returns true if `load_op` is the LOAD_VAR counterpart of `store_op`
    /// (same type width).
    fn load_matches_store(load_op: u8, store_op: u8) -> bool {
        matches!(
            (store_op, load_op),
            (opcode::STORE_VAR_I32, opcode::LOAD_VAR_I32)
                | (opcode::STORE_VAR_I64, opcode::LOAD_VAR_I64)
                | (opcode::STORE_VAR_F32, opcode::LOAD_VAR_F32)
                | (opcode::STORE_VAR_F64, opcode::LOAD_VAR_F64)
        )
    }

    // --- Push ops (no operand, push 1) ---
    emit_push_op!(emit_load_true, opcode::LOAD_TRUE);
    emit_push_op!(emit_load_false, opcode::LOAD_FALSE);
    /// Emits DUP (duplicates top of stack). Net: +1.
    pub fn emit_dup(&mut self) {
        self.emit_opcode(opcode::DUP);
        self.push_stack(1);
    }

    // --- Load ops (u16 operand, push 1) ---
    emit_load_u16!(emit_load_const_i32, opcode::LOAD_CONST_I32);
    emit_load_u16!(emit_load_const_i64, opcode::LOAD_CONST_I64);
    emit_load_u16!(emit_load_const_f32, opcode::LOAD_CONST_F32);
    emit_load_u16!(emit_load_const_f64, opcode::LOAD_CONST_F64);
    emit_load_var_index!(emit_load_var_i32, opcode::LOAD_VAR_I32);
    emit_load_var_index!(emit_load_var_i64, opcode::LOAD_VAR_I64);
    emit_load_var_index!(emit_load_var_f32, opcode::LOAD_VAR_F32);
    emit_load_var_index!(emit_load_var_f64, opcode::LOAD_VAR_F64);

    // --- Store ops (VarIndex operand, pop 1) ---
    emit_store_var_index!(emit_store_var_i32, opcode::STORE_VAR_I32);
    emit_store_var_index!(emit_store_var_i64, opcode::STORE_VAR_I64);
    emit_store_var_index!(emit_store_var_f32, opcode::STORE_VAR_F32);
    emit_store_var_index!(emit_store_var_f64, opcode::STORE_VAR_F64);

    // --- Binary ops (pops 2, pushes 1 = net pop 1) ---
    emit_binop!(emit_add_i32, opcode::ADD_I32);
    emit_binop!(emit_sub_i32, opcode::SUB_I32);
    emit_binop!(emit_mul_i32, opcode::MUL_I32);
    emit_binop!(emit_div_i32, opcode::DIV_I32);
    emit_binop!(emit_mod_i32, opcode::MOD_I32);
    emit_binop!(emit_add_i64, opcode::ADD_I64);
    emit_binop!(emit_sub_i64, opcode::SUB_I64);
    emit_binop!(emit_mul_i64, opcode::MUL_I64);
    emit_binop!(emit_div_i64, opcode::DIV_I64);
    emit_binop!(emit_mod_i64, opcode::MOD_I64);
    emit_binop!(emit_div_u32, opcode::DIV_U32);
    emit_binop!(emit_mod_u32, opcode::MOD_U32);
    emit_binop!(emit_div_u64, opcode::DIV_U64);
    emit_binop!(emit_mod_u64, opcode::MOD_U64);
    emit_binop!(emit_add_f32, opcode::ADD_F32);
    emit_binop!(emit_sub_f32, opcode::SUB_F32);
    emit_binop!(emit_mul_f32, opcode::MUL_F32);
    emit_binop!(emit_div_f32, opcode::DIV_F32);
    emit_binop!(emit_add_f64, opcode::ADD_F64);
    emit_binop!(emit_sub_f64, opcode::SUB_F64);
    emit_binop!(emit_mul_f64, opcode::MUL_F64);
    emit_binop!(emit_div_f64, opcode::DIV_F64);
    emit_binop!(emit_eq_i32, opcode::EQ_I32);
    emit_binop!(emit_ne_i32, opcode::NE_I32);
    emit_binop!(emit_lt_i32, opcode::LT_I32);
    emit_binop!(emit_le_i32, opcode::LE_I32);
    emit_binop!(emit_gt_i32, opcode::GT_I32);
    emit_binop!(emit_ge_i32, opcode::GE_I32);
    emit_binop!(emit_eq_i64, opcode::EQ_I64);
    emit_binop!(emit_ne_i64, opcode::NE_I64);
    emit_binop!(emit_lt_i64, opcode::LT_I64);
    emit_binop!(emit_le_i64, opcode::LE_I64);
    emit_binop!(emit_gt_i64, opcode::GT_I64);
    emit_binop!(emit_ge_i64, opcode::GE_I64);
    emit_binop!(emit_lt_u32, opcode::LT_U32);
    emit_binop!(emit_le_u32, opcode::LE_U32);
    emit_binop!(emit_gt_u32, opcode::GT_U32);
    emit_binop!(emit_ge_u32, opcode::GE_U32);
    emit_binop!(emit_lt_u64, opcode::LT_U64);
    emit_binop!(emit_le_u64, opcode::LE_U64);
    emit_binop!(emit_gt_u64, opcode::GT_U64);
    emit_binop!(emit_ge_u64, opcode::GE_U64);
    emit_binop!(emit_eq_f32, opcode::EQ_F32);
    emit_binop!(emit_ne_f32, opcode::NE_F32);
    emit_binop!(emit_lt_f32, opcode::LT_F32);
    emit_binop!(emit_le_f32, opcode::LE_F32);
    emit_binop!(emit_gt_f32, opcode::GT_F32);
    emit_binop!(emit_ge_f32, opcode::GE_F32);
    emit_binop!(emit_eq_f64, opcode::EQ_F64);
    emit_binop!(emit_ne_f64, opcode::NE_F64);
    emit_binop!(emit_lt_f64, opcode::LT_F64);
    emit_binop!(emit_le_f64, opcode::LE_F64);
    emit_binop!(emit_gt_f64, opcode::GT_F64);
    emit_binop!(emit_ge_f64, opcode::GE_F64);
    emit_binop!(emit_bool_and, opcode::BOOL_AND);
    emit_binop!(emit_bool_or, opcode::BOOL_OR);
    emit_binop!(emit_bool_xor, opcode::BOOL_XOR);
    emit_binop!(emit_bit_and_32, opcode::BIT_AND_32);
    emit_binop!(emit_bit_or_32, opcode::BIT_OR_32);
    emit_binop!(emit_bit_xor_32, opcode::BIT_XOR_32);
    emit_binop!(emit_bit_and_64, opcode::BIT_AND_64);
    emit_binop!(emit_bit_or_64, opcode::BIT_OR_64);
    emit_binop!(emit_bit_xor_64, opcode::BIT_XOR_64);

    // --- Stack manipulation ops ---
    /// Emits SWAP (swaps top two values). Net: 0.
    pub fn emit_swap(&mut self) {
        self.emit_opcode(opcode::SWAP);
    }

    // --- Unary ops (pops 1, pushes 1 = no stack change) ---
    emit_unaryop!(emit_neg_i32, opcode::NEG_I32);
    emit_unaryop!(emit_neg_i64, opcode::NEG_I64);
    emit_unaryop!(emit_neg_f32, opcode::NEG_F32);
    emit_unaryop!(emit_neg_f64, opcode::NEG_F64);
    emit_unaryop!(emit_bool_not, opcode::BOOL_NOT);
    emit_unaryop!(emit_bit_not_32, opcode::BIT_NOT_32);
    emit_unaryop!(emit_bit_not_64, opcode::BIT_NOT_64);
    emit_unaryop!(emit_trunc_i8, opcode::TRUNC_I8);
    emit_unaryop!(emit_trunc_u8, opcode::TRUNC_U8);
    emit_unaryop!(emit_trunc_i16, opcode::TRUNC_I16);
    emit_unaryop!(emit_trunc_u16, opcode::TRUNC_U16);

    // --- Reference (indirect) ops ---

    /// Emits LOAD_INDIRECT with the form the value loaded is held in.
    /// Pops 1 (reference), pushes 1 (value). Net: 0.
    pub fn emit_load_indirect(&mut self, form: ValueForm) {
        self.emit_opcode(opcode::LOAD_INDIRECT);
        self.bytecode.push(form.as_u8());
    }

    /// Emits STORE_INDIRECT with the form the value stored is held in.
    /// Pops 2 (value and reference). Net: -2.
    pub fn emit_store_indirect(&mut self, form: ValueForm) {
        self.emit_opcode(opcode::STORE_INDIRECT);
        self.bytecode.push(form.as_u8());
        self.pop_stack(2);
    }

    /// Emits LOAD_ARRAY with var_index and desc_index operands.
    /// Pops 1 (flat index already on stack), pushes 1 (element value). Net: 0.
    #[allow(dead_code)]
    pub fn emit_load_array(&mut self, var_index: VarIndex, desc_index: u16) {
        self.emit_opcode(opcode::LOAD_ARRAY);
        self.bytecode.extend_from_slice(&var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
        // Pop index, push value = no net change
        self.pop_stack(1);
        self.push_stack(1);
    }

    /// Emits REF_ELEM with var_index and desc_index operands.
    /// Pops 1 (flat index), pushes 1 (the element's reference). Net: 0.
    pub fn emit_ref_elem(&mut self, var_index: VarIndex, desc_index: u16) {
        self.emit_opcode(opcode::REF_ELEM);
        self.bytecode.extend_from_slice(&var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
        self.pop_stack(1);
        self.push_stack(1);
    }

    /// Emits STORE_ARRAY with var_index and desc_index operands.
    /// Pops 2 (value and flat index). Net: -2.
    #[allow(dead_code)]
    pub fn emit_store_array(&mut self, var_index: VarIndex, desc_index: u16) {
        self.emit_opcode(opcode::STORE_ARRAY);
        self.bytecode.extend_from_slice(&var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
        self.pop_stack(2);
    }

    /// Emits LOAD_ARRAY_DEREF with ref_var_index and desc_index operands,
    /// and the form the element loaded is held in.
    /// Pops 1 (flat index), pushes 1 (element value). Net: 0.
    pub fn emit_load_array_deref(
        &mut self,
        ref_var_index: VarIndex,
        desc_index: u16,
        form: ValueForm,
    ) {
        self.emit_opcode(opcode::LOAD_ARRAY_DEREF);
        self.bytecode
            .extend_from_slice(&ref_var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
        self.bytecode.push(form.as_u8());
        self.pop_stack(1);
        self.push_stack(1);
    }

    /// Emits STORE_ARRAY_DEREF with ref_var_index and desc_index operands,
    /// and the form the element stored is held in.
    /// Pops 2 (value and flat index). Net: -2.
    pub fn emit_store_array_deref(
        &mut self,
        ref_var_index: VarIndex,
        desc_index: u16,
        form: ValueForm,
    ) {
        self.emit_opcode(opcode::STORE_ARRAY_DEREF);
        self.bytecode
            .extend_from_slice(&ref_var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
        self.bytecode.push(form.as_u8());
        self.pop_stack(2);
    }

    /// Emits COPY_REGION with dst_var, dst_desc and src_desc operands.
    ///
    /// The source's data-region offset must already be on the stack. The copy
    /// length is not emitted — the VM derives it from the two descriptors and
    /// traps if they disagree. Pops 1 (source offset). Net: -1.
    pub fn emit_copy_region(&mut self, dst_var: VarIndex, dst_desc: u16, src_desc: u16) {
        self.emit_opcode(opcode::COPY_REGION);
        self.bytecode.extend_from_slice(&dst_var.to_le_bytes());
        self.bytecode.extend_from_slice(&dst_desc.to_le_bytes());
        self.bytecode.extend_from_slice(&src_desc.to_le_bytes());
        self.pop_stack(1);
    }

    /// Emits COPY_REGION_DEREF with ref_var, dst_desc and src_desc operands:
    /// COPY_REGION into the region the reference in `ref_var` refers to.
    /// Pops 1 (source offset). Net: -1.
    pub fn emit_copy_region_deref(&mut self, ref_var: VarIndex, dst_desc: u16, src_desc: u16) {
        self.emit_opcode(opcode::COPY_REGION_DEREF);
        self.bytecode.extend_from_slice(&ref_var.to_le_bytes());
        self.bytecode.extend_from_slice(&dst_desc.to_le_bytes());
        self.bytecode.extend_from_slice(&src_desc.to_le_bytes());
        self.pop_stack(1);
    }

    /// Emits STR_INIT_ARRAY with var_index and desc_index operands.
    /// Initializes all string headers in an array. No stack effect.
    pub fn emit_str_init_array(&mut self, var_index: VarIndex, desc_index: u16) {
        self.emit_opcode(opcode::STR_INIT_ARRAY);
        self.bytecode.extend_from_slice(&var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
    }

    /// Emits STR_LOAD_ARRAY_ELEM with var_index and desc_index operands.
    /// Pops flat_index, pushes buf_idx. Net: 0.
    pub fn emit_str_load_array_elem(&mut self, var_index: VarIndex, desc_index: u16) {
        self.emit_opcode(opcode::STR_LOAD_ARRAY_ELEM);
        self.bytecode.extend_from_slice(&var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
        self.pop_stack(1);
        self.push_stack(1);
        self.alloc_temp_buf();
    }

    /// Emits STR_STORE_ARRAY_ELEM with var_index and desc_index operands.
    /// Pops flat_index and buf_idx. Net: -2.
    pub fn emit_str_store_array_elem(&mut self, var_index: VarIndex, desc_index: u16) {
        self.emit_opcode(opcode::STR_STORE_ARRAY_ELEM);
        self.bytecode.extend_from_slice(&var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
        self.pop_stack(2);
        self.release_temp_buf();
    }

    /// Emits STR_LOAD_ARRAY_DEREF with ref_var_index and desc_index operands.
    /// Pops flat_index, pushes buf_idx. Net: 0.
    pub fn emit_str_load_array_deref(&mut self, ref_var_index: VarIndex, desc_index: u16) {
        self.emit_opcode(opcode::STR_LOAD_ARRAY_DEREF);
        self.bytecode
            .extend_from_slice(&ref_var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
        self.pop_stack(1);
        self.push_stack(1);
        self.alloc_temp_buf();
    }

    /// Emits STR_STORE_ARRAY_DEREF with ref_var_index and desc_index
    /// operands. Pops flat_index and buf_idx. Net: -2.
    pub fn emit_str_store_array_deref(&mut self, ref_var_index: VarIndex, desc_index: u16) {
        self.emit_opcode(opcode::STR_STORE_ARRAY_DEREF);
        self.bytecode
            .extend_from_slice(&ref_var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&desc_index.to_le_bytes());
        self.pop_stack(2);
        self.release_temp_buf();
    }

    /// Emits BUILTIN with a function ID.
    /// All builtins pop `arg_count` values and push one result.
    /// The arg count is looked up from `opcode::builtin::arg_count_opt()`.
    ///
    /// Returns an internal error, emitting nothing, when `func_id` is not a
    /// known built-in: every caller passes a `builtin` constant or an ID
    /// from codegen's own lookup tables, so an unknown one is a codegen bug.
    pub fn emit_builtin(&mut self, func_id: u16) -> Result<(), Diagnostic> {
        let arg_count =
            opcode::builtin::arg_count_opt(func_id).ok_or_else(Diagnostic::internal_error)?;
        self.emit_opcode(opcode::BUILTIN);
        self.bytecode.extend_from_slice(&func_id.to_le_bytes());
        // Net effect: pop arg_count, push 1 = pop (arg_count - 1)
        if arg_count > 1 {
            self.pop_stack(arg_count - 1);
        }
        if opcode::builtin::allocates_temp_buf(func_id) {
            self.alloc_temp_buf();
        }
        Ok(())
    }

    /// Creates a new unbound label for use as a jump target.
    pub fn create_label(&mut self) -> Label {
        let index = self.labels.len();
        self.labels.push(None);
        Label(index)
    }

    /// Binds a label to the current bytecode position.
    /// Binds a label to the current bytecode position.
    /// Clears the peephole trackers because a jump may land here.
    pub fn bind_label(&mut self, label: Label) {
        self.labels[label.0] = Some(self.bytecode.len());
        self.last_load = None;
        self.last_store = None;
    }

    /// Emits JMP with a placeholder offset targeting the given label.
    pub fn emit_jmp(&mut self, label: Label) {
        let instruction_offset = self.bytecode.len();
        self.emit_opcode(opcode::JMP);
        self.bytecode.extend_from_slice(&0i16.to_le_bytes());
        self.patches.push(PendingPatch {
            instruction_offset,
            operand_delta: JMP_OPERAND_DELTA,
            label,
        });
    }

    /// Emits JMP_IF_NOT with a placeholder offset targeting the given label.
    /// Pops the condition value from the stack.
    pub fn emit_jmp_if_not(&mut self, label: Label) {
        let instruction_offset = self.bytecode.len();
        self.emit_opcode(opcode::JMP_IF_NOT);
        self.bytecode.extend_from_slice(&0i16.to_le_bytes());
        self.patches.push(PendingPatch {
            instruction_offset,
            operand_delta: JMP_OPERAND_DELTA,
            label,
        });
        self.pop_stack(1);
    }

    /// Emits `CMP_BR_I32` (fused compare-and-branch on a 32-bit signed
    /// integer variable against a constant pool entry). Branches to `target`
    /// when `cmp_op(vars[var_index], const_pool[const_idx])` is true.
    /// Stack effect: 0.
    pub fn emit_cmp_br_i32(
        &mut self,
        cmp_op_byte: u8,
        var_index: VarIndex,
        const_idx: u16,
        target: Label,
    ) {
        self.emit_cmp_br(
            opcode::CMP_BR_I32,
            cmp_op_byte,
            var_index,
            const_idx,
            target,
        );
    }

    /// Emits `CMP_BR_I64` (fused compare-and-branch on a 64-bit signed
    /// integer variable against a constant pool entry). See `emit_cmp_br_i32`.
    pub fn emit_cmp_br_i64(
        &mut self,
        cmp_op_byte: u8,
        var_index: VarIndex,
        const_idx: u16,
        target: Label,
    ) {
        self.emit_cmp_br(
            opcode::CMP_BR_I64,
            cmp_op_byte,
            var_index,
            const_idx,
            target,
        );
    }

    fn emit_cmp_br(
        &mut self,
        op: u8,
        cmp_op_byte: u8,
        var_index: VarIndex,
        const_idx: u16,
        target: Label,
    ) {
        debug_assert!(
            opcode::cmp_op::is_valid(cmp_op_byte),
            "emit_cmp_br requires a valid cmp_op byte"
        );
        let instruction_offset = self.bytecode.len();
        self.emit_opcode(op);
        self.bytecode.push(cmp_op_byte);
        self.bytecode.extend_from_slice(&var_index.to_le_bytes());
        self.bytecode.extend_from_slice(&const_idx.to_le_bytes());
        debug_assert_eq!(
            self.bytecode.len() - instruction_offset,
            CMP_BR_OPERAND_DELTA,
            "CMP_BR_OPERAND_DELTA must name where the branch offset is written"
        );
        self.bytecode.extend_from_slice(&0i16.to_le_bytes());
        self.patches.push(PendingPatch {
            instruction_offset,
            operand_delta: CMP_BR_OPERAND_DELTA,
            label: target,
        });
        // Stack effect: 0 (no pushes, no pops).
    }

    /// Emits STR_INIT with data_offset, max_length, and char_width operands.
    /// Initializes a STRING/WSTRING variable's header in the data region. The
    /// `char_width` (1 = narrow STRING, 2 = wide WSTRING) is written into the
    /// header so the VM can verify encoding and scale byte spans (ADR-0035).
    pub fn emit_str_init(&mut self, data_offset: u32, max_length: u16, char_width: CharWidth) {
        self.emit_opcode(opcode::STR_INIT);
        self.bytecode.extend_from_slice(&data_offset.to_le_bytes());
        self.bytecode.extend_from_slice(&max_length.to_le_bytes());
        self.bytecode.push(char_width.byte_width());
        // No stack effect.
    }

    /// Emits LOAD_CONST_STR with a constant pool index.
    /// Loads a string literal from the constant pool into a temp buffer and pushes buf_idx.
    pub fn emit_load_const_str(&mut self, pool_index: u16) {
        self.emit_opcode(opcode::LOAD_CONST_STR);
        self.bytecode.extend_from_slice(&pool_index.to_le_bytes());
        self.push_stack(1);
        self.alloc_temp_buf();
    }

    /// Emits STR_STORE_VAR with a data_offset operand.
    /// Pops buf_idx from the stack and copies the temp buffer contents to the data region.
    pub fn emit_str_store_var(&mut self, data_offset: u32) {
        self.emit_opcode(opcode::STR_STORE_VAR);
        self.bytecode.extend_from_slice(&data_offset.to_le_bytes());
        self.pop_stack(1);
        self.release_temp_buf();
    }

    /// Emits STR_LOAD_VAR with a data_offset operand.
    /// Copies a string from the data region into a temp buffer and pushes buf_idx.
    #[allow(dead_code)]
    pub fn emit_str_load_var(&mut self, data_offset: u32) {
        self.emit_opcode(opcode::STR_LOAD_VAR);
        self.bytecode.extend_from_slice(&data_offset.to_le_bytes());
        self.push_stack(1);
        self.alloc_temp_buf();
    }

    /// Emits LEN_STR with a data_offset operand.
    /// Reads the current length of a STRING variable from the data region
    /// and pushes the result as an i32.
    pub fn emit_len_str(&mut self, data_offset: u32) {
        self.emit_opcode(opcode::LEN_STR);
        self.bytecode.extend_from_slice(&data_offset.to_le_bytes());
        self.push_stack(1);
    }

    /// Emits FIND_STR with two data_offset operands.
    /// Finds the first occurrence of IN2 within IN1 and pushes the
    /// 1-based position as an i32 (0 if not found).
    pub fn emit_find_str(&mut self, in1_data_offset: u32, in2_data_offset: u32) {
        self.emit_opcode(opcode::FIND_STR);
        self.bytecode
            .extend_from_slice(&in1_data_offset.to_le_bytes());
        self.bytecode
            .extend_from_slice(&in2_data_offset.to_le_bytes());
        self.push_stack(1);
    }

    /// Emits REPLACE_STR with two data_offset operands.
    /// Pops P (i32) then L (i32) from stack, replaces L characters at
    /// position P in IN1 with IN2, and pushes the result buf_idx.
    pub fn emit_replace_str(&mut self, in1_data_offset: u32, in2_data_offset: u32) {
        self.emit_opcode(opcode::REPLACE_STR);
        self.bytecode
            .extend_from_slice(&in1_data_offset.to_le_bytes());
        self.bytecode
            .extend_from_slice(&in2_data_offset.to_le_bytes());
        // Net effect: pop 2 (L, P), push 1 (buf_idx) = pop 1
        self.pop_stack(1);
        self.alloc_temp_buf();
    }

    /// Emits INSERT_STR with two data_offset operands.
    /// Pops P (i32) from stack, inserts IN2 into IN1 after position P,
    /// and pushes the result buf_idx.
    pub fn emit_insert_str(&mut self, in1_data_offset: u32, in2_data_offset: u32) {
        self.emit_opcode(opcode::INSERT_STR);
        self.bytecode
            .extend_from_slice(&in1_data_offset.to_le_bytes());
        self.bytecode
            .extend_from_slice(&in2_data_offset.to_le_bytes());
        // Net effect: pop 1 (P), push 1 (buf_idx) = 0
        self.alloc_temp_buf();
    }

    /// Emits DELETE_STR with a data_offset operand.
    /// Pops P (i32) then L (i32) from stack, deletes L characters from
    /// IN1 starting at position P, and pushes the result buf_idx.
    pub fn emit_delete_str(&mut self, in1_data_offset: u32) {
        self.emit_opcode(opcode::DELETE_STR);
        self.bytecode
            .extend_from_slice(&in1_data_offset.to_le_bytes());
        // Net effect: pop 2 (L, P), push 1 (buf_idx) = pop 1
        self.pop_stack(1);
        self.alloc_temp_buf();
    }

    /// Emits LEFT_STR with a data_offset operand.
    /// Pops L (i32) from stack, returns the leftmost L characters of IN,
    /// and pushes the result buf_idx.
    pub fn emit_left_str(&mut self, in_data_offset: u32) {
        self.emit_opcode(opcode::LEFT_STR);
        self.bytecode
            .extend_from_slice(&in_data_offset.to_le_bytes());
        // Net effect: pop 1 (L), push 1 (buf_idx) = 0
        self.alloc_temp_buf();
    }

    /// Emits RIGHT_STR with a data_offset operand.
    /// Pops L (i32) from stack, returns the rightmost L characters of IN,
    /// and pushes the result buf_idx.
    pub fn emit_right_str(&mut self, in_data_offset: u32) {
        self.emit_opcode(opcode::RIGHT_STR);
        self.bytecode
            .extend_from_slice(&in_data_offset.to_le_bytes());
        // Net effect: pop 1 (L), push 1 (buf_idx) = 0
        self.alloc_temp_buf();
    }

    /// Emits MID_STR with a data_offset operand.
    /// Pops P (i32) then L (i32) from stack, returns L characters from
    /// IN starting at position P, and pushes the result buf_idx.
    pub fn emit_mid_str(&mut self, in_data_offset: u32) {
        self.emit_opcode(opcode::MID_STR);
        self.bytecode
            .extend_from_slice(&in_data_offset.to_le_bytes());
        // Net effect: pop 2 (L, P), push 1 (buf_idx) = pop 1
        self.pop_stack(1);
        self.alloc_temp_buf();
    }

    /// Emits CONCAT_STR with two data_offset operands.
    /// Concatenates IN1 and IN2, pushes the result buf_idx.
    pub fn emit_concat_str(&mut self, in1_data_offset: u32, in2_data_offset: u32) {
        self.emit_opcode(opcode::CONCAT_STR);
        self.bytecode
            .extend_from_slice(&in1_data_offset.to_le_bytes());
        self.bytecode
            .extend_from_slice(&in2_data_offset.to_le_bytes());
        self.push_stack(1);
        self.alloc_temp_buf();
    }

    /// Emits POP (discards top of stack).
    pub fn emit_pop(&mut self) {
        self.emit_opcode(opcode::POP);
        self.pop_stack(1);
    }

    /// Emits FB_LOAD_INSTANCE with a variable index.
    pub fn emit_fb_load_instance(&mut self, var_index: VarIndex) {
        self.emit_opcode(opcode::FB_LOAD_INSTANCE);
        self.bytecode.extend_from_slice(&var_index.to_le_bytes());
        self.push_stack(1);
    }

    /// Emits FB_STORE_PARAM with a field index.
    /// Pops one value (the parameter); fb_ref remains on stack.
    pub fn emit_fb_store_param(&mut self, field: u8) {
        self.emit_opcode(opcode::FB_STORE_PARAM);
        self.bytecode.push(field);
        self.pop_stack(1);
    }

    /// Emits FB_LOAD_PARAM with a field index.
    /// Pushes one value (the output parameter); fb_ref remains on stack.
    pub fn emit_fb_load_param(&mut self, field: u8) {
        self.emit_opcode(opcode::FB_LOAD_PARAM);
        self.bytecode.push(field);
        self.push_stack(1);
    }

    /// Emits FB_CALL with a type_id.
    /// Net stack effect: 0 (fb_ref stays on stack).
    pub fn emit_fb_call(&mut self, type_id: FbTypeId) {
        self.emit_opcode(opcode::FB_CALL);
        self.bytecode.extend_from_slice(&type_id.to_le_bytes());
    }

    /// Emits METHOD_CALL (OOP extension, ADR-0041 Phase 1 static dispatch).
    ///
    /// `fb_ref` (pushed by a preceding [`Emitter::emit_fb_load_instance`])
    /// remains on the stack, matching [`Emitter::emit_fb_call`]. Pops
    /// `num_params` arguments from above `fb_ref`, then -- if the method
    /// has a return type -- pushes the return value on top of `fb_ref`
    /// (the caller is responsible for discarding both, in that order,
    /// once done with the call).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_method_call(
        &mut self,
        function_id: FunctionId,
        field_var_off: VarIndex,
        num_fields: u8,
        param_var_off: VarIndex,
        num_params: u16,
        has_return_value: bool,
        callee_max_stack: u16,
    ) {
        self.emit_opcode(opcode::METHOD_CALL);
        self.bytecode.extend_from_slice(&function_id.to_le_bytes());
        self.bytecode
            .extend_from_slice(&field_var_off.to_le_bytes());
        self.bytecode.push(num_fields);
        self.bytecode
            .extend_from_slice(&param_var_off.to_le_bytes());
        if num_params > 0 {
            self.pop_stack(num_params);
        }
        // Account for the callee's stack usage on the shared stack.
        if callee_max_stack > 0 {
            self.push_stack(callee_max_stack);
            self.pop_stack(callee_max_stack);
        }
        if has_return_value {
            self.push_stack(1);
        }
    }

    /// Emits CALL with a function ID and variable offset.
    /// Pops `num_params` arguments and pushes one return value, or none when
    /// `has_return_value` is false.
    /// `var_offset` is the absolute variable table index where the
    /// function's parameters start.
    pub fn emit_call(
        &mut self,
        function_id: FunctionId,
        num_params: u16,
        var_offset: VarIndex,
        has_return_value: bool,
        callee_max_stack: u16,
    ) {
        self.emit_opcode(opcode::CALL);
        self.bytecode.extend_from_slice(&function_id.to_le_bytes());
        self.bytecode.extend_from_slice(&var_offset.to_le_bytes());
        if num_params > 0 {
            self.pop_stack(num_params);
        }
        // Account for the callee's stack usage on the shared stack.
        // The callee will use up to callee_max_stack slots on top of the
        // current depth, then leave its return value, if it has one.
        if callee_max_stack > 0 {
            self.push_stack(callee_max_stack);
            self.pop_stack(callee_max_stack);
        }
        if has_return_value {
            self.push_stack(1);
        }
    }

    /// Emits RET (return with value on stack).
    pub fn emit_ret(&mut self) {
        self.emit_opcode(opcode::RET);
    }

    /// Emits RET_VOID.
    pub fn emit_ret_void(&mut self) {
        self.emit_opcode(opcode::RET_VOID);
    }

    /// Returns the accumulated bytecode with all pending jump patches resolved.
    ///
    /// Peephole optimizations (consecutive load → DUP, store-load → insert
    /// DUP before STORE) are applied inline during emission. The pass-based
    /// optimizer runs on the un-patched bytes, so it must be given
    /// [`Self::unpatched_code`] and its result handed back through
    /// [`Self::apply_optimized`] before this is called.
    pub fn bytecode(&mut self) -> Result<&[u8], Diagnostic> {
        self.patch_jumps()?;
        Ok(&self.bytecode)
    }

    /// Returns the emitted bytes with their jump operands still unresolved,
    /// alongside the offsets those jumps target.
    ///
    /// The target set is derived from the pending patches rather than from
    /// every bound label: a label that is bound but never jumped to
    /// constrains nothing, and protecting its position would needlessly
    /// block a peephole there.
    pub(crate) fn unpatched_code(&self) -> Result<UnpatchedCode<'_>, Diagnostic> {
        let jump_targets = self
            .patches
            .iter()
            .map(|patch| self.bound_label(patch.label))
            .collect::<Result<_, _>>()?;
        Ok(UnpatchedCode {
            bytecode: &self.bytecode,
            jump_targets,
        })
    }

    /// Replaces the emitted bytes with the optimizer's output, moving every
    /// label and pending patch to where `offset_map` says its instruction now
    /// starts.
    ///
    /// The jump operands are still placeholders afterwards;
    /// [`Self::bytecode`] resolves them against the new positions.
    pub(crate) fn apply_optimized(&mut self, bytecode: Vec<u8>, offset_map: &OffsetMap) {
        // The optimizer never removes a branch instruction — no pass matches
        // a pair containing one — so a patch's instruction start always maps
        // to the same instruction rather than snapping forward to the next.
        let opcodes: Vec<u8> = self
            .patches
            .iter()
            .map(|patch| self.bytecode[patch.instruction_offset])
            .collect();

        self.bytecode = bytecode;
        for (patch, opcode) in self.patches.iter_mut().zip(opcodes) {
            patch.instruction_offset = offset_map[&patch.instruction_offset];
            debug_assert_eq!(
                self.bytecode[patch.instruction_offset], opcode,
                "the optimizer moved a branch instruction away from its patch"
            );
        }
        for label in self.labels.iter_mut().flatten() {
            *label = offset_map[label];
        }
    }

    /// Returns the maximum stack depth reached during emission.
    pub fn max_stack_depth(&self) -> u16 {
        self.max_stack_depth
    }

    /// Returns the most temporary string buffers this function ever holds
    /// live at one time.
    pub fn max_temp_depth(&self) -> u16 {
        self.max_temp_depth
    }

    /// Returns the operand-stack depth the emitter is currently tracking.
    ///
    /// Pair with [`Self::reset_stack_depth`] around the arms of a branch.
    pub fn stack_depth(&self) -> u16 {
        self.current_stack_depth
    }

    /// Restores the tracked operand-stack depth to `depth`.
    ///
    /// The emitter counts depth in *emission* order, so it sums the arms of a
    /// branch as if they ran back to back. That is harmless for statement
    /// bodies, which are stack-neutral, but an expression arm leaves a value
    /// behind: without this, every conditionally-evaluated expression would
    /// inflate `max_stack_depth` by a slot. Record the depth before the first
    /// arm and reset to it before emitting the second, so the depth after the
    /// merge is the depth one arm actually delivers.
    ///
    /// This only corrects the emitter's own bookkeeping. What ships is checked
    /// against the real control-flow graph by
    /// [`ironplc_container::verify_stack_balance`].
    pub fn reset_stack_depth(&mut self, depth: u16) {
        self.current_stack_depth = depth;
    }

    /// Resolves all pending jump patches by computing relative offsets.
    fn patch_jumps(&mut self) -> Result<(), Diagnostic> {
        for patch in std::mem::take(&mut self.patches) {
            let label_pos = self.bound_label(patch.label)?;
            // Offset is relative to the byte after the i16 operand
            let patch_offset = patch.patch_offset();
            let next_pc = patch_offset + 2;
            let offset = (label_pos as isize - next_pc as isize) as i16;
            let bytes = offset.to_le_bytes();
            self.bytecode[patch_offset] = bytes[0];
            self.bytecode[patch_offset + 1] = bytes[1];
        }
        Ok(())
    }

    /// The position a jump's label was bound to. A jump to a label that was
    /// never bound is a bug in the code that emitted it.
    fn bound_label(&self, label: Label) -> Result<usize, Diagnostic> {
        self.labels
            .get(label.0)
            .copied()
            .flatten()
            .ok_or_else(Diagnostic::internal_error)
    }

    fn push_stack(&mut self, count: u16) {
        self.current_stack_depth += count;
        if self.current_stack_depth > self.max_stack_depth {
            self.max_stack_depth = self.current_stack_depth;
        }
    }

    fn pop_stack(&mut self, count: u16) {
        self.current_stack_depth = self.current_stack_depth.saturating_sub(count);
    }

    /// Records that the instruction just emitted allocates a temp buffer.
    fn alloc_temp_buf(&mut self) {
        self.current_temp_depth = self.current_temp_depth.saturating_add(1);
        if self.current_temp_depth > self.max_temp_depth {
            self.max_temp_depth = self.current_temp_depth;
        }
    }

    /// Records that the instruction just emitted consumes a temp buffer.
    ///
    /// Saturates at zero, mirroring [`Self::pop_stack`]: a function whose
    /// body consumes a buffer its caller produced (a `STRING`-returning
    /// call) legitimately releases more than it allocated.
    fn release_temp_buf(&mut self) {
        self.current_temp_depth = self.current_temp_depth.saturating_sub(1);
    }
}

impl Default for Emitter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emitter_when_load_const_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);

        assert_eq!(
            em.bytecode().unwrap(),
            &[opcode::LOAD_CONST_I32, 0x00, 0x00]
        );
    }

    #[test]
    fn emitter_when_load_var_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_var_i32(VarIndex::new(1));

        assert_eq!(em.bytecode().unwrap(), &[opcode::LOAD_VAR_I32, 0x01, 0x00]);
    }

    #[test]
    fn emitter_when_store_var_then_correct_bytecode() {
        let mut em = Emitter::new();
        // Need something on the stack first
        em.emit_load_const_i32(0);
        em.emit_store_var_i32(VarIndex::new(0));

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::STORE_VAR_I32,
                0x00,
                0x00
            ]
        );
    }

    #[test]
    fn emitter_when_add_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_add_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::ADD_I32
            ]
        );
    }

    #[test]
    fn emitter_when_sub_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_sub_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::SUB_I32
            ]
        );
    }

    #[test]
    fn emitter_when_sub_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x - 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_sub_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_mul_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_mul_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::MUL_I32
            ]
        );
    }

    #[test]
    fn emitter_when_mul_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x * 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_mul_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_div_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_div_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::DIV_I32
            ]
        );
    }

    #[test]
    fn emitter_when_div_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x / 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_div_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_mod_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_mod_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::MOD_I32
            ]
        );
    }

    #[test]
    fn emitter_when_mod_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x MOD 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_mod_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_neg_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_var_i32(VarIndex::new(0));
        em.emit_neg_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[opcode::LOAD_VAR_I32, 0x00, 0x00, opcode::NEG_I32]
        );
    }

    #[test]
    fn emitter_when_neg_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := -x
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_neg_i32(); // stack: 1 (pop 1, push 1)
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 1);
    }

    #[test]
    fn emitter_when_ret_void_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_ret_void();

        assert_eq!(em.bytecode().unwrap(), &[opcode::RET_VOID]);
    }

    #[test]
    fn emitter_when_steel_thread_then_tracks_max_stack_depth() {
        let mut em = Emitter::new();
        // x := 10
        em.emit_load_const_i32(0); // stack: 1
        em.emit_store_var_i32(VarIndex::new(0)); // stack: 0
                                                 // y := x + 32
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(1); // stack: 2
        em.emit_add_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0
        em.emit_ret_void();

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_large_pool_index_then_little_endian() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(256);

        // 256 in little-endian u16 is [0x00, 0x01]
        assert_eq!(
            em.bytecode().unwrap(),
            &[opcode::LOAD_CONST_I32, 0x00, 0x01]
        );
    }

    #[test]
    fn emitter_when_builtin_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_builtin(opcode::builtin::EXPT_I32).unwrap();

        // LOAD_CONST pool:0, LOAD_CONST pool:1, BUILTIN 0x0340
        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::BUILTIN,
                0x40,
                0x03
            ]
        );
    }

    #[test]
    fn emitter_when_builtin_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x ** 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_builtin(opcode::builtin::EXPT_I32).unwrap(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_builtin_1_arg_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := ABS(x)
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_builtin(opcode::builtin::ABS_I32).unwrap(); // stack: 1 (pop 1, push 1)
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 1);
    }

    #[test]
    fn emitter_when_builtin_3_arg_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := LIMIT(mn, x, mx)
        em.emit_load_const_i32(0); // stack: 1
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 2
        em.emit_load_const_i32(1); // stack: 3
        em.emit_builtin(opcode::builtin::LIMIT_I32).unwrap(); // stack: 1 (pop 3, push 1)
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 3);
    }

    #[test]
    fn emitter_when_eq_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_eq_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::EQ_I32
            ]
        );
    }

    #[test]
    fn emitter_when_eq_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x = 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_eq_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_ne_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_ne_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::NE_I32
            ]
        );
    }

    #[test]
    fn emitter_when_ne_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x <> 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_ne_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_lt_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_lt_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::LT_I32
            ]
        );
    }

    #[test]
    fn emitter_when_lt_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x < 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_lt_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_le_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_le_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::LE_I32
            ]
        );
    }

    #[test]
    fn emitter_when_le_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x <= 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_le_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_gt_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_gt_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::GT_I32
            ]
        );
    }

    #[test]
    fn emitter_when_gt_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x > 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_gt_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_ge_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_ge_i32();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::GE_I32
            ]
        );
    }

    #[test]
    fn emitter_when_ge_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := x >= 5
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_const_i32(0); // stack: 2
        em.emit_ge_i32(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_bool_and_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_bool_and();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::BOOL_AND
            ]
        );
    }

    #[test]
    fn emitter_when_bool_and_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_var_i32(VarIndex::new(1)); // stack: 2
        em.emit_bool_and(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(2)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_bool_or_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_bool_or();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::BOOL_OR
            ]
        );
    }

    #[test]
    fn emitter_when_bool_or_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_var_i32(VarIndex::new(1)); // stack: 2
        em.emit_bool_or(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(2)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_bool_xor_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_bool_xor();

        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::BOOL_XOR
            ]
        );
    }

    #[test]
    fn emitter_when_bool_xor_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_load_var_i32(VarIndex::new(1)); // stack: 2
        em.emit_bool_xor(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(2)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_bool_not_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_var_i32(VarIndex::new(0));
        em.emit_bool_not();

        assert_eq!(
            em.bytecode().unwrap(),
            &[opcode::LOAD_VAR_I32, 0x00, 0x00, opcode::BOOL_NOT]
        );
    }

    #[test]
    fn emitter_when_bool_not_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        // y := NOT x
        em.emit_load_var_i32(VarIndex::new(0)); // stack: 1
        em.emit_bool_not(); // stack: 1 (pop 1, push 1)
        em.emit_store_var_i32(VarIndex::new(1)); // stack: 0

        assert_eq!(em.max_stack_depth(), 1);
    }

    #[test]
    fn emitter_when_load_true_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_true();

        assert_eq!(em.bytecode().unwrap(), &[opcode::LOAD_TRUE]);
    }

    #[test]
    fn emitter_when_load_true_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_true(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(0)); // stack: 0

        assert_eq!(em.max_stack_depth(), 1);
    }

    #[test]
    fn emitter_when_load_false_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_false();

        assert_eq!(em.bytecode().unwrap(), &[opcode::LOAD_FALSE]);
    }

    #[test]
    fn emitter_when_load_false_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_false(); // stack: 1
        em.emit_store_var_i32(VarIndex::new(0)); // stack: 0

        assert_eq!(em.max_stack_depth(), 1);
    }

    #[test]
    fn emitter_when_jmp_then_correct_bytecode() {
        let mut em = Emitter::new();
        let label = em.create_label();
        em.emit_jmp(label);
        em.bind_label(label);

        // JMP with offset 0 (target is immediately after the instruction)
        assert_eq!(em.bytecode().unwrap(), &[opcode::JMP, 0x00, 0x00]);
    }

    #[test]
    fn emitter_when_jmp_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0); // stack: 1
        let label = em.create_label();
        em.emit_jmp(label);
        em.bind_label(label);
        em.emit_store_var_i32(VarIndex::new(0)); // stack: 0

        // JMP does not change stack depth
        assert_eq!(em.max_stack_depth(), 1);
    }

    #[test]
    fn emitter_when_jmp_if_not_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0); // push condition
        let label = em.create_label();
        em.emit_jmp_if_not(label);
        em.bind_label(label);

        // LOAD_CONST_I32 pool:0, JMP_IF_NOT offset:0
        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::JMP_IF_NOT,
                0x00,
                0x00
            ]
        );
    }

    #[test]
    fn emitter_when_jmp_if_not_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0); // stack: 1
        let label = em.create_label();
        em.emit_jmp_if_not(label); // stack: 0 (pops condition)
        em.bind_label(label);

        assert_eq!(em.max_stack_depth(), 1);
    }

    #[test]
    fn emitter_when_call_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0); // arg 1
        em.emit_load_const_i32(1); // arg 2
        em.emit_call(FunctionId::new(2), 2, VarIndex::new(5), true, 0); // CALL function 2, 2 params, var_offset=5

        // LOAD_CONST pool:0, LOAD_CONST pool:1, CALL func:2 var_offset:5
        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::CALL,
                0x02,
                0x00,
                0x05,
                0x00
            ]
        );
    }

    #[test]
    fn emitter_when_call_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0); // stack: 1
        em.emit_load_const_i32(1); // stack: 2
        em.emit_call(FunctionId::new(2), 2, VarIndex::new(5), true, 0); // pop 2 args, push 1 result = stack: 1
        em.emit_store_var_i32(VarIndex::new(0)); // stack: 0

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_ret_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_var_i32(VarIndex::new(0));
        em.emit_ret();

        assert_eq!(
            em.bytecode().unwrap(),
            &[opcode::LOAD_VAR_I32, 0x00, 0x00, opcode::RET]
        );
    }

    #[test]
    fn emitter_when_forward_jump_then_patches_correctly() {
        let mut em = Emitter::new();
        let label = em.create_label();
        em.emit_jmp(label);
        // Emit 4 bytes of filler (a LOAD_CONST_I32)
        em.emit_load_const_i32(0);
        em.bind_label(label);

        // JMP offset should be 3 (skip over the LOAD_CONST_I32 which is 3 bytes)
        assert_eq!(
            em.bytecode().unwrap(),
            &[opcode::JMP, 0x03, 0x00, opcode::LOAD_CONST_I32, 0x00, 0x00]
        );
    }

    #[test]
    fn emitter_when_load_array_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0); // push flat index
        em.emit_load_array(VarIndex::new(3), 7); // var_index=3, desc_index=7

        // LOAD_CONST pool:0, LOAD_ARRAY var:3 desc:7
        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_ARRAY,
                0x03,
                0x00,
                0x07,
                0x00
            ]
        );
    }

    #[test]
    fn emitter_when_load_array_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0); // stack: 1 (flat index)
        em.emit_load_array(VarIndex::new(3), 7); // stack: 1 (pop index, push value)
        em.emit_store_var_i32(VarIndex::new(0)); // stack: 0

        assert_eq!(em.max_stack_depth(), 1);
    }

    #[test]
    fn emitter_when_store_array_then_correct_bytecode() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0); // push value
        em.emit_load_const_i32(1); // push flat index
        em.emit_store_array(VarIndex::new(5), 2); // var_index=5, desc_index=2

        // LOAD_CONST pool:0, LOAD_CONST pool:1, STORE_ARRAY var:5 desc:2
        assert_eq!(
            em.bytecode().unwrap(),
            &[
                opcode::LOAD_CONST_I32,
                0x00,
                0x00,
                opcode::LOAD_CONST_I32,
                0x01,
                0x00,
                opcode::STORE_ARRAY,
                0x05,
                0x00,
                0x02,
                0x00
            ]
        );
    }

    #[test]
    fn emitter_when_store_array_then_tracks_stack_depth() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0); // stack: 1 (value)
        em.emit_load_const_i32(1); // stack: 2 (flat index)
        em.emit_store_array(VarIndex::new(5), 2); // stack: 0 (pops 2)

        assert_eq!(em.max_stack_depth(), 2);
    }

    #[test]
    fn emitter_when_emit_dup_then_emits_dup_opcode_and_increments_stack() {
        let mut em = Emitter::new();
        em.emit_dup();

        assert_eq!(em.bytecode().unwrap(), &[opcode::DUP]);
        assert_eq!(em.max_stack_depth(), 1);
    }

    #[test]
    fn emitter_when_emit_swap_then_emits_swap_opcode_and_preserves_stack() {
        let mut em = Emitter::new();
        em.emit_swap();

        assert_eq!(em.bytecode().unwrap(), &[opcode::SWAP]);
        assert_eq!(em.max_stack_depth(), 0);
    }

    #[test]
    fn emitter_default_when_constructed_then_matches_new() {
        let mut default_em: Emitter = Default::default();
        let mut new_em = Emitter::new();

        assert_eq!(default_em.bytecode().unwrap(), new_em.bytecode().unwrap());
        assert_eq!(default_em.max_stack_depth(), new_em.max_stack_depth());
    }

    #[test]
    fn emitter_line_map_when_no_position_set_then_no_entries_recorded() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_ret_void();
        assert!(em.take_line_map().is_empty());
    }

    #[test]
    fn emitter_line_map_when_position_set_then_records_entry_at_next_opcode_offset() {
        let mut em = Emitter::new();
        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(10),
            SourceColumn::new(5),
        );
        em.emit_ret_void();
        let entries = em.take_line_map();
        assert_eq!(
            entries,
            vec![EmittedLineMapEntry {
                bytecode_offset: 0,
                file_id: SourceFileId::new(0),
                source_line: SourceLine::new(10),
                source_column: SourceColumn::new(5),
            }],
        );
    }

    #[test]
    fn emitter_line_map_when_consecutive_opcodes_share_position_then_dedupes_to_one_entry() {
        let mut em = Emitter::new();
        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(7),
            SourceColumn::new(1),
        );
        em.emit_load_const_i32(0);
        em.emit_load_const_i32(1);
        em.emit_add_i32();
        em.emit_ret_void();
        let entries = em.take_line_map();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].source_line.raw(), 7);
        assert_eq!(entries[0].bytecode_offset, 0);
    }

    #[test]
    fn emitter_line_map_when_position_changes_then_records_new_entry_at_boundary() {
        let mut em = Emitter::new();
        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(1),
            SourceColumn::new(1),
        );
        em.emit_load_const_i32(0); // 3 bytes at offset 0
        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(2),
            SourceColumn::new(1),
        );
        em.emit_load_const_i32(1); // 3 bytes at offset 3
        let entries = em.take_line_map();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].bytecode_offset, 0);
        assert_eq!(entries[0].source_line.raw(), 1);
        assert_eq!(entries[1].bytecode_offset, 3);
        assert_eq!(entries[1].source_line.raw(), 2);
    }

    #[test]
    fn emitter_line_map_when_file_changes_then_records_new_entry_even_at_same_line_column() {
        let mut em = Emitter::new();
        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(1),
            SourceColumn::new(1),
        );
        em.emit_load_const_i32(0);
        // Same line/column, different file — must record a new entry.
        em.set_source_position(
            SourceFileId::new(1),
            SourceLine::new(1),
            SourceColumn::new(1),
        );
        em.emit_load_const_i32(1);
        let entries = em.take_line_map();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].file_id.raw(), 0);
        assert_eq!(entries[1].file_id.raw(), 1);
        assert_eq!(entries[1].bytecode_offset, 3);
    }

    #[test]
    fn emitter_line_map_when_clear_position_then_subsequent_opcodes_omit_entries() {
        let mut em = Emitter::new();
        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(1),
            SourceColumn::new(1),
        );
        em.emit_load_const_i32(0);
        em.clear_source_position();
        em.emit_load_const_i32(1);
        em.emit_ret_void();
        let entries = em.take_line_map();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].source_line.raw(), 1);
    }

    #[test]
    fn emitter_line_map_when_store_then_load_dup_optimized_then_no_entry_for_elided_load() {
        // The store-load peephole inserts DUP before the STORE and elides
        // the LOAD entirely. A line_map entry would have nowhere to point,
        // so we expect the LOAD's source position not to produce a new
        // entry. The STORE, recorded under its own position, must remain.
        let mut em = Emitter::new();
        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(1),
            SourceColumn::new(1),
        );
        em.emit_load_const_i32(0);
        em.emit_store_var_i32(VarIndex::new(0));
        // Same source position for the LOAD that should be elided.
        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(2),
            SourceColumn::new(1),
        );
        em.emit_load_var_i32(VarIndex::new(0));
        let entries = em.take_line_map();
        // Only the LOAD_CONST entry at line 1 is present; the LOAD_VAR at
        // line 2 was elided by the peephole so no entry exists for it.
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].source_line.raw(), 1);
    }

    #[test]
    fn emitter_line_map_when_take_called_then_subsequent_emissions_start_fresh() {
        let mut em = Emitter::new();
        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(1),
            SourceColumn::new(1),
        );
        em.emit_ret_void();
        let first = em.take_line_map();
        assert_eq!(first.len(), 1);

        em.set_source_position(
            SourceFileId::new(0),
            SourceLine::new(2),
            SourceColumn::new(2),
        );
        em.emit_ret_void();
        let second = em.take_line_map();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].source_line.raw(), 2);
    }

    #[test]
    fn emitter_when_no_string_ops_then_zero_temp_depth() {
        let mut em = Emitter::new();
        em.emit_load_const_i32(0);
        em.emit_store_var_i32(VarIndex::new(0));
        em.emit_builtin(opcode::builtin::EXPT_I32).unwrap();

        assert_eq!(em.max_temp_depth(), 0);
    }

    #[test]
    fn emitter_when_each_allocating_string_op_then_raises_temp_depth() {
        let mut em = Emitter::new();
        em.emit_load_const_str(0); // 1
        em.emit_str_load_var(0); // 2
        em.emit_str_load_array_elem(VarIndex::new(0), 0); // 3
        em.emit_replace_str(0, 0); // 4
        em.emit_insert_str(0, 0); // 5
        em.emit_delete_str(0); // 6
        em.emit_left_str(0); // 7
        em.emit_right_str(0); // 8
        em.emit_mid_str(0); // 9
        em.emit_concat_str(0, 0); // 10
        em.emit_builtin(opcode::builtin::CONV_I32_TO_STR).unwrap(); // 11
        em.emit_str_load_array_deref(VarIndex::new(0), 0); // 12

        assert_eq!(em.max_temp_depth(), 12);
    }

    #[test]
    fn emitter_when_string_consuming_ops_then_no_temp_depth() {
        let mut em = Emitter::new();
        em.emit_len_str(0);
        em.emit_find_str(0, 0);
        em.emit_builtin(opcode::builtin::CMP_STR).unwrap();
        em.emit_builtin(opcode::builtin::CONV_STR_TO_I32_REJECT_TRAP)
            .unwrap();

        assert_eq!(em.max_temp_depth(), 0);
    }

    /// The shape a string statement compiles to: allocate a buffer, spill
    /// it into the data region, and be back where we started. Repeating it
    /// -- what a loop body does at run time -- must not raise the peak,
    /// because the VM hands the same slot back each time.
    #[test]
    fn emitter_when_alloc_and_consume_repeated_then_temp_depth_stays_one() {
        let mut em = Emitter::new();
        em.emit_concat_str(0, 0);
        em.emit_str_store_var(0);
        em.emit_concat_str(0, 0);
        em.emit_str_store_var(0);
        em.emit_concat_str(0, 0);
        em.emit_str_store_var(0);

        assert_eq!(em.max_temp_depth(), 1);
    }

    /// The string array stores consume a buffer, so they have to release
    /// too: the later CONCAT reuses the slot rather than stacking on top of
    /// it.
    #[test]
    fn emitter_when_string_array_element_stored_then_temp_depth_stays_one() {
        let mut em = Emitter::new();
        em.emit_str_load_var(0);
        em.emit_load_const_i32(0);
        em.emit_str_store_array_elem(VarIndex::new(0), 0);
        em.emit_str_load_var(0);
        em.emit_load_const_i32(0);
        em.emit_str_store_array_deref(VarIndex::new(0), 0);
        em.emit_concat_str(0, 0);
        em.emit_str_store_var(0);

        assert_eq!(em.max_temp_depth(), 1);
    }

    #[test]
    fn bytecode_when_jump_label_never_bound_then_internal_error() {
        let mut em = Emitter::new();
        let label = em.create_label();
        em.emit_jmp(label);

        let diagnostic = em.bytecode().unwrap_err();

        assert_eq!(diagnostic.code, "P9998");
    }

    #[test]
    fn unpatched_code_when_jump_label_never_bound_then_internal_error() {
        let mut em = Emitter::new();
        let label = em.create_label();
        em.emit_jmp(label);

        let diagnostic = em.unpatched_code().err().unwrap();

        assert_eq!(diagnostic.code, "P9998");
    }

    #[test]
    fn emit_builtin_when_unknown_function_id_then_internal_error() {
        let mut em = Emitter::new();

        let diagnostic = em.emit_builtin(0xFFFF).unwrap_err();

        assert_eq!(diagnostic.code, "P9998");
    }

    #[test]
    fn emit_builtin_when_unknown_function_id_then_emits_nothing() {
        let mut em = Emitter::new();

        let _ = em.emit_builtin(0xFFFF);

        assert!(em.bytecode().unwrap().is_empty());
    }
}
