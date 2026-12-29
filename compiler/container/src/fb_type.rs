//! Well-known function block type IDs for intrinsic dispatch.

use crate::policy::{FTrigFirstCall, TimeStorage};

/// TON (on-delay timer).
pub const TON: u16 = 0x0010;
/// TOF (off-delay timer).
pub const TOF: u16 = 0x0011;
/// TP (pulse timer).
pub const TP: u16 = 0x0012;
/// TON whose `PT` and `ET` are unsigned counts of milliseconds:
/// [`TimeStorage::UnsignedMilliseconds`]. [`TON`] is the signed one.
pub const TON_UNSIGNED: u16 = 0x0013;
/// TOF whose `PT` and `ET` are unsigned counts of milliseconds.
pub const TOF_UNSIGNED: u16 = 0x0014;
/// TP whose `PT` and `ET` are unsigned counts of milliseconds.
pub const TP_UNSIGNED: u16 = 0x0015;

/// The `FB_CALL` type ids of TON, TOF and TP whose `TIME` is stored as
/// `storage` says (ADR-0088).
pub const fn timers(storage: TimeStorage) -> [u16; 3] {
    match storage {
        TimeStorage::SignedMilliseconds => [TON, TOF, TP],
        TimeStorage::UnsignedMilliseconds => [TON_UNSIGNED, TOF_UNSIGNED, TP_UNSIGNED],
    }
}
/// CTU_DINT: CTU counting in a signed 32-bit integer.
pub const CTU_DINT: u16 = 0x0020;
/// CTD_DINT: CTD counting in a signed 32-bit integer.
pub const CTD_DINT: u16 = 0x0021;
/// CTUD_DINT: CTUD counting in a signed 32-bit integer.
pub const CTUD_DINT: u16 = 0x0022;
/// CTU_UDINT: CTU counting in an unsigned 32-bit integer.
pub const CTU_UDINT: u16 = 0x0023;
/// CTD_UDINT: CTD counting in an unsigned 32-bit integer.
pub const CTD_UDINT: u16 = 0x0024;
/// CTUD_UDINT: CTUD counting in an unsigned 32-bit integer.
pub const CTUD_UDINT: u16 = 0x0025;
/// CTU_LINT: CTU counting in a signed 64-bit integer.
pub const CTU_LINT: u16 = 0x0026;
/// CTD_LINT: CTD counting in a signed 64-bit integer.
pub const CTD_LINT: u16 = 0x0027;
/// CTUD_LINT: CTUD counting in a signed 64-bit integer.
pub const CTUD_LINT: u16 = 0x0028;
/// CTU_ULINT: CTU counting in an unsigned 64-bit integer.
pub const CTU_ULINT: u16 = 0x0029;
/// CTD_ULINT: CTD counting in an unsigned 64-bit integer.
pub const CTD_ULINT: u16 = 0x002A;
/// CTUD_ULINT: CTUD counting in an unsigned 64-bit integer.
pub const CTUD_ULINT: u16 = 0x002B;
/// CTU_INT: CTU counting in a signed 16-bit integer. `CTU` counts with it
/// too.
pub const CTU_INT: u16 = 0x002C;
/// CTD_INT: CTD counting in a signed 16-bit integer. `CTD` counts with it
/// too.
pub const CTD_INT: u16 = 0x002D;
/// CTUD_INT: CTUD counting in a signed 16-bit integer. `CTUD` counts with
/// it too.
pub const CTUD_INT: u16 = 0x002E;
/// CTU_WORD: CTU counting in an unsigned 16-bit integer.
pub const CTU_WORD: u16 = 0x0050;
/// CTD_WORD: CTD counting in an unsigned 16-bit integer.
pub const CTD_WORD: u16 = 0x0051;
/// CTUD_WORD: CTUD counting in an unsigned 16-bit integer.
pub const CTUD_WORD: u16 = 0x0052;
/// SR (set-reset bistable, set dominant).
pub const SR: u16 = 0x0030;
/// RS (reset-set bistable, reset dominant).
pub const RS: u16 = 0x0031;
/// R_TRIG (rising edge detector).
pub const R_TRIG: u16 = 0x0040;
/// F_TRIG (falling edge detector) that reports no edge on its first
/// execution: [`FTrigFirstCall::NoEdge`]. The id `F_TRIG` had before the
/// policy, which keeps its meaning.
pub const F_TRIG_NO_FIRST_EDGE: u16 = 0x0041;
/// F_TRIG (falling edge detector) as IEC 61131-3 table 45 declares it, whose
/// first execution with `CLK` `FALSE` is an edge: [`FTrigFirstCall::Edge`].
pub const F_TRIG_FIRST_EDGE: u16 = 0x0042;

/// The `FB_CALL` type id of the F_TRIG that behaves as `first_call` says.
pub const fn f_trig(first_call: FTrigFirstCall) -> u16 {
    match first_call {
        FTrigFirstCall::Edge => F_TRIG_FIRST_EDGE,
        FTrigFirstCall::NoEdge => F_TRIG_NO_FIRST_EDGE,
    }
}
