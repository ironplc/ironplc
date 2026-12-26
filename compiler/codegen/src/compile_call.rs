//! The standard library as this backend sees it: the conversion between two
//! operation types, and the field layout of each standard function block,
//! which runs in the VM.

use std::collections::HashMap;

use ironplc_container::policy::FTrigFirstCall;
use ironplc_container::{opcode, FbTypeId};
use ironplc_ir::lowered::{CounterWidth, FirstCall, PouId, Program, StandardFunctionBlock};
use ironplc_ir::Diagnostic;

use super::compile::{OpWidth, Signedness, VarTypeInfo};
use crate::emit::Emitter;

/// Emits the appropriate conversion BUILTIN opcode for the source->target
/// type transition. Does nothing for same-domain integer conversions that
/// are handled by the Slot's sign-extension and truncation.
pub(crate) fn emit_conversion_opcode(
    emitter: &mut Emitter,
    source: &VarTypeInfo,
    target: &VarTypeInfo,
) -> Result<(), Diagnostic> {
    use opcode::builtin::*;
    use OpWidth::*;
    use Signedness::*;

    let func_id = match (
        source.op_width,
        source.signedness,
        target.op_width,
        target.signedness,
    ) {
        // Same OpWidth: no conversion needed (truncation handles sub-width)
        (W32, _, W32, _) | (W64, _, W64, _) => None,

        // W32 signed -> W64: sign extension already in Slot, no-op
        (W32, Signed, W64, _) => None,

        // W32 unsigned -> W64: need zero-extension
        (W32, Unsigned, W64, _) => Some(CONV_U32_TO_I64),

        // W64 -> W32: as_i32() truncation at store time, no-op
        (W64, _, W32, _) => None,

        // Integer -> Float
        (W32, Signed, F32, _) => Some(CONV_I32_TO_F32),
        (W32, Signed, F64, _) => Some(CONV_I32_TO_F64),
        (W64, Signed, F32, _) => Some(CONV_I64_TO_F32),
        (W64, Signed, F64, _) => Some(CONV_I64_TO_F64),
        (W32, Unsigned, F32, _) => Some(CONV_U32_TO_F32),
        (W32, Unsigned, F64, _) => Some(CONV_U32_TO_F64),
        (W64, Unsigned, F32, _) => Some(CONV_U64_TO_F32),
        (W64, Unsigned, F64, _) => Some(CONV_U64_TO_F64),

        // Float -> Integer
        (F32, _, W32, Signed) => Some(CONV_F32_TO_I32),
        (F32, _, W64, Signed) => Some(CONV_F32_TO_I64),
        (F64, _, W32, Signed) => Some(CONV_F64_TO_I32),
        (F64, _, W64, Signed) => Some(CONV_F64_TO_I64),
        (F32, _, W32, Unsigned) => Some(CONV_F32_TO_U32),
        (F32, _, W64, Unsigned) => Some(CONV_F32_TO_U64),
        (F64, _, W32, Unsigned) => Some(CONV_F64_TO_U32),
        (F64, _, W64, Unsigned) => Some(CONV_F64_TO_U64),

        // Float -> Float
        (F32, _, F64, _) => Some(CONV_F32_TO_F64),
        (F64, _, F32, _) => Some(CONV_F64_TO_F32),

        // Same float width (shouldn't happen, but handle gracefully)
        (F32, _, F32, _) | (F64, _, F64, _) => None,
    };
    match func_id {
        Some(func_id) => emitter.emit_builtin(func_id),
        None => Ok(()),
    }
}

// --- FB type helpers and string conversion (moved from compile.rs) ---

/// The VM block that runs the standard function block `block`, as
/// `(type_id, total_num_fields, declared_fields)`.
///
/// The VM numbers a block's fields in the order the block declares them, so
/// the field a declaration lists at position `n`, below `declared_fields`,
/// is the VM's field `n` whatever its name: a library that declares the
/// block under other input names, as `Tc2_Standard`'s `RS` declares `SET`
/// where IEC 61131-3 has `S`, reaches the same fields. The fields from
/// `declared_fields` to `total_num_fields` are the VM's own.
///
/// The analyzer records which standard block a type is on the type itself,
/// so a user-defined block named like one never reaches this table.
pub(crate) fn standard_fb_layout(block: StandardFunctionBlock) -> (FbTypeId, usize, u8) {
    use CounterWidth::*;
    use StandardFunctionBlock::*;
    let (type_id, fields, declared) = match block {
        Ton(count) => (timer_ids(count)[0], 6, TIMER_FIELDS),
        Tof(count) => (timer_ids(count)[1], 6, TIMER_FIELDS),
        Tp(count) => (timer_ids(count)[2], 6, TIMER_FIELDS),
        // Each width of a counter counts in its own type.
        Ctu(Int) => (opcode::fb_type::CTU_INT, 6, CTU_FIELDS),
        Ctu(Dint) => (opcode::fb_type::CTU_DINT, 6, CTU_FIELDS),
        Ctu(Udint) => (opcode::fb_type::CTU_UDINT, 6, CTU_FIELDS),
        Ctu(Lint) => (opcode::fb_type::CTU_LINT, 6, CTU_FIELDS),
        Ctu(Ulint) => (opcode::fb_type::CTU_ULINT, 6, CTU_FIELDS),
        Ctu(Word) => (opcode::fb_type::CTU_WORD, 6, CTU_FIELDS),
        Ctd(Int) => (opcode::fb_type::CTD_INT, 6, CTD_FIELDS),
        Ctd(Dint) => (opcode::fb_type::CTD_DINT, 6, CTD_FIELDS),
        Ctd(Udint) => (opcode::fb_type::CTD_UDINT, 6, CTD_FIELDS),
        Ctd(Lint) => (opcode::fb_type::CTD_LINT, 6, CTD_FIELDS),
        Ctd(Ulint) => (opcode::fb_type::CTD_ULINT, 6, CTD_FIELDS),
        Ctd(Word) => (opcode::fb_type::CTD_WORD, 6, CTD_FIELDS),
        Ctud(Int) => (opcode::fb_type::CTUD_INT, 10, CTUD_FIELDS),
        Ctud(Dint) => (opcode::fb_type::CTUD_DINT, 10, CTUD_FIELDS),
        Ctud(Udint) => (opcode::fb_type::CTUD_UDINT, 10, CTUD_FIELDS),
        Ctud(Lint) => (opcode::fb_type::CTUD_LINT, 10, CTUD_FIELDS),
        Ctud(Ulint) => (opcode::fb_type::CTUD_ULINT, 10, CTUD_FIELDS),
        Ctud(Word) => (opcode::fb_type::CTUD_WORD, 10, CTUD_FIELDS),
        Sr => (opcode::fb_type::SR, 3, BISTABLE_FIELDS),
        Rs => (opcode::fb_type::RS, 3, BISTABLE_FIELDS),
        RTrig => (opcode::fb_type::R_TRIG, 3, EDGE_FIELDS),
        FTrig(first_call) => (
            opcode::fb_type::f_trig(match first_call {
                FirstCall::Edge => FTrigFirstCall::Edge,
                FirstCall::NoEdge => FTrigFirstCall::NoEdge,
            }),
            3,
            EDGE_FIELDS,
        ),
    };
    (FbTypeId::new(type_id), fields, declared)
}

/// The `FB_CALL` type ids of TON, TOF and TP that count their `PT` and `ET`
/// as `count` says (ADR-0088).
fn timer_ids(count: ironplc_ir::lowered::TimerCount) -> [u16; 3] {
    opcode::fb_type::timers(match count {
        ironplc_ir::lowered::TimerCount::Signed => {
            ironplc_container::policy::TimeStorage::SignedMilliseconds
        }
        ironplc_ir::lowered::TimerCount::Unsigned => {
            ironplc_container::policy::TimeStorage::UnsignedMilliseconds
        }
    })
}

/// The standard function block each POU of `program` stands for, which
/// runs in the VM: the block whose VM block [`standard_fb_layout`] gives a
/// lowered call of the POU.
pub(crate) fn standard_blocks(program: &Program) -> HashMap<PouId, StandardFunctionBlock> {
    let pous = program.pous();
    pous.ids()
        .filter_map(|pou| Some((pou, pous.standard_block(pou)?)))
        .collect()
}

/// The fields a timer (`TON`, `TOF`, `TP`) declares: `IN`, `PT`, `Q` and
/// `ET`. Its fields 4 and 5 (the start time and whether it runs) are the
/// VM's.
const TIMER_FIELDS: u8 = 4;

/// The fields `CTU` and `CTD` declare: `CU` or `CD`, `R` or `LD`, `PV`, `Q`
/// and `CV`. Field 5 (the previous `CU` or `CD`) is the VM's.
const CTU_FIELDS: u8 = 5;
const CTD_FIELDS: u8 = 5;

/// The fields `CTUD` declares: `CU`, `CD`, `R`, `LD`, `PV`, `QU`, `QD` and
/// `CV`. Fields 8 and 9 (the previous `CU` and `CD`) are the VM's.
const CTUD_FIELDS: u8 = 8;

/// The fields `SR` and `RS` declare: the set and reset inputs, in the order
/// each declares them, and `Q1`.
const BISTABLE_FIELDS: u8 = 3;

/// The fields `R_TRIG` and `F_TRIG` declare before their memory: `CLK` and
/// `Q`. Field 2 (`M`) is the VM's.
const EDGE_FIELDS: u8 = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use spec_test_macro::spec_test;

    #[spec_test(REQ_CW_codegen_004)]
    #[test]
    fn standard_fb_layout_when_word_counter_then_word_type_id() {
        let ids = [
            StandardFunctionBlock::Ctu(CounterWidth::Word),
            StandardFunctionBlock::Ctd(CounterWidth::Word),
            StandardFunctionBlock::Ctud(CounterWidth::Word),
        ]
        .map(|block| standard_fb_layout(block).0);

        assert_eq!(
            ids,
            [
                opcode::fb_type::CTU_WORD,
                opcode::fb_type::CTD_WORD,
                opcode::fb_type::CTUD_WORD
            ]
            .map(FbTypeId::new)
        );
    }
}
