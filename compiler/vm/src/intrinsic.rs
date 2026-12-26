//! Native intrinsic implementations for standard function blocks.

use ironplc_container::policy::FTrigFirstCall;

use crate::error::Trap;

/// Field byte size (all fields are 8-byte aligned slots).
const FIELD_SIZE: usize = 8;

/// Reads the first `N` bytes of `field` from an FB instance.
///
/// Returns [`Trap::DataRegionOutOfBounds`] when `instance` is too short. The
/// intrinsic sees only its own instance slice, so the offset in the trap is
/// the field's byte offset within the instance. `FB_CALL` sizes that slice to
/// the FB's field count before calling, so this trap means a field index
/// here disagrees with that count: a VM defect, not a malformed program.
fn read_field<const N: usize>(instance: &[u8], field: usize) -> Result<[u8; N], Trap> {
    let offset = field * FIELD_SIZE;
    instance
        .get(offset..offset + N)
        .and_then(|bytes| <[u8; N]>::try_from(bytes).ok())
        .ok_or(Trap::DataRegionOutOfBounds(offset as u32))
}

/// Writes the whole of `field` in an FB instance. Traps as [`read_field`].
fn write_field(instance: &mut [u8], field: usize, bytes: [u8; FIELD_SIZE]) -> Result<(), Trap> {
    let offset = field * FIELD_SIZE;
    let slot: &mut [u8; FIELD_SIZE] = instance
        .get_mut(offset..offset + FIELD_SIZE)
        .and_then(|slot| slot.try_into().ok())
        .ok_or(Trap::DataRegionOutOfBounds(offset as u32))?;
    *slot = bytes;
    Ok(())
}

/// Reads an i32 from an FB instance field.
fn read_i32(instance: &[u8], field: usize) -> Result<i32, Trap> {
    read_field::<4>(instance, field).map(i32::from_le_bytes)
}

/// Writes an i32 to an FB instance field, sign-extended as
/// [`ironplc_container::Slot::from_i32`] holds it, so that `FB_LOAD_PARAM` reads
/// the field as the slot a store of the same value would have written.
fn write_i32(instance: &mut [u8], field: usize, value: i32) -> Result<(), Trap> {
    write_field(instance, field, i64::from(value).to_le_bytes())
}

/// Reads an i64 from an FB instance field.
fn read_i64(instance: &[u8], field: usize) -> Result<i64, Trap> {
    read_field::<8>(instance, field).map(i64::from_le_bytes)
}

/// Writes an i64 to an FB instance field.
fn write_i64(instance: &mut [u8], field: usize, value: i64) -> Result<(), Trap> {
    write_field(instance, field, value.to_le_bytes())
}

/// Shared field indices for timer FBs (TON, TOF, TP).
/// All timer FBs use the same 6-field layout.
const TIMER_IN: usize = 0;
const TIMER_PT: usize = 1;
const TIMER_Q: usize = 2;
const TIMER_ET: usize = 3;
const TIMER_START_TIME: usize = 4; // hidden
/// TON's hidden running flag: 1 while timing, 0 otherwise. TOF and TP keep
/// a state of their own in this field ([`TOF_STATE`], [`TP_STATE`]).
const TIMER_RUNNING: usize = 5;

/// TOF's state, in the hidden field TON keeps [`TIMER_RUNNING`] in.
///
/// It holds one of [`TOF_IDLE`], [`TOF_ON`] and [`TOF_TIMING`]. [`TOF_ON`]
/// records that IN was TRUE on the previous call, as a `PREV_IN` field
/// would: a falling edge of IN needs it, and IN being FALSE does not make
/// one. `Q` cannot stand in for it, because a program can assign `Q`.
const TOF_STATE: usize = 5;
/// IN has not been TRUE since the instance was initialized.
const TOF_IDLE: i32 = 0;
/// The off-delay is timing, or has run out, since IN last fell.
const TOF_TIMING: i32 = 1;
/// IN was TRUE on the previous call.
const TOF_ON: i32 = 2;

/// TP's state, in the hidden field TON keeps [`TIMER_RUNNING`] in.
///
/// It holds one of [`TP_IDLE`], [`TP_PULSE`] and [`TP_HELD`]. Outside a
/// pulse it records whether IN was TRUE on the previous call, as a `PREV_IN`
/// field would: a rising edge needs IN FALSE there, so IN held TRUE after a
/// pulse starts no second one.
const TP_STATE: usize = 5;
/// No pulse, and IN was FALSE on the previous call, or there was none.
const TP_IDLE: i32 = 0;
/// A pulse is running.
const TP_PULSE: i32 = 1;
/// The pulse has ended, and IN was TRUE on the previous call.
const TP_HELD: i32 = 2;

/// Number of fields (including hidden) for a timer FB instance.
pub const TIMER_INSTANCE_FIELDS: usize = 6;

/// How a timer reads its `PT` and `ET`: as signed or unsigned 32-bit counts
/// of milliseconds, as the `TIME` storage policy its program was compiled
/// under says (ADR-0088). The `FB_CALL` type id carries it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerCount {
    Signed,
    Unsigned,
}

/// The timer's `PT`, widened to 64 bits as `count` reads it.
fn read_pt(instance: &[u8], count: TimerCount) -> Result<i64, Trap> {
    let raw = read_i32(instance, TIMER_PT)?;
    Ok(match count {
        TimerCount::Signed => i64::from(raw),
        TimerCount::Unsigned => i64::from(raw as u32),
    })
}

/// The milliseconds since the timer started, at `cycle_time`. A signed timer
/// keeps the 32-bit count it always had, which wraps after about 24.8 days;
/// an unsigned one counts in 64 bits, so it reaches any `PT` it can hold.
fn elapsed(instance: &[u8], cycle_time: i64, count: TimerCount) -> Result<i64, Trap> {
    let start_time = read_i64(instance, TIMER_START_TIME)?;
    let elapsed_ms = (cycle_time - start_time) / 1000;
    Ok(match count {
        TimerCount::Signed => i64::from(elapsed_ms as i32),
        TimerCount::Unsigned => elapsed_ms,
    })
}

/// Executes one scan of the TON (on-delay timer) intrinsic.
///
/// # Arguments
/// * `instance` - Mutable slice of the FB instance memory (6 fields * 8 bytes = 48 bytes).
/// * `cycle_time` - Current scan cycle time in microseconds.
///
/// # TON behavior (IEC 61131-3 section 2.5.2.3.1):
/// - When IN rises (FALSE->TRUE): start timing, ET=0, Q=FALSE
/// - While IN is TRUE: ET increments up to PT. When ET >= PT, Q becomes TRUE.
/// - When IN falls (TRUE->FALSE): Q=FALSE, ET=0, stop timing.
///
/// PT and ET are 32-bit milliseconds, signed or unsigned as `count` says
/// (ADR-0088). The hidden start_time is i64 microseconds
/// (matching cycle_time). Elapsed time is converted from microseconds to
/// milliseconds for comparison with PT and assignment to ET.
pub fn ton(instance: &mut [u8], cycle_time: i64, count: TimerCount) -> Result<(), Trap> {
    let in_val = read_i32(instance, TIMER_IN)? != 0;
    let pt = read_pt(instance, count)?;
    let running = read_i32(instance, TIMER_RUNNING)? != 0;

    if in_val {
        if !running {
            // Rising edge: start timing
            write_i64(instance, TIMER_START_TIME, cycle_time)?;
            write_i32(instance, TIMER_RUNNING, 1)?;
            write_i32(instance, TIMER_ET, 0)?;
            write_i32(instance, TIMER_Q, 0)?;
        } else {
            // Timing in progress
            let elapsed_ms = elapsed(instance, cycle_time, count)?;
            let et = if elapsed_ms > pt { pt } else { elapsed_ms };
            write_i32(instance, TIMER_ET, et as i32)?;
            if et >= pt {
                write_i32(instance, TIMER_Q, 1)?;
            }
        }
    } else {
        // IN is FALSE: reset
        write_i32(instance, TIMER_Q, 0)?;
        write_i32(instance, TIMER_ET, 0)?;
        write_i32(instance, TIMER_RUNNING, 0)?;
    }
    Ok(())
}

/// Executes one scan of the TOF (off-delay timer) intrinsic.
///
/// # Arguments
/// * `instance` - Mutable slice of the FB instance memory (6 fields * 8 bytes = 48 bytes).
/// * `cycle_time` - Current scan cycle time in microseconds.
///
/// # TOF behavior (IEC 61131-3 section 2.5.2.3.2):
/// - When IN is TRUE: Q=TRUE, ET=0, stop timing.
/// - When IN falls (TRUE->FALSE): start timing, ET=0, Q=TRUE.
/// - While IN is FALSE and timing: ET increments up to PT. When ET >= PT, Q becomes FALSE.
/// - If IN returns to TRUE while timing: reset.
/// - Until IN is first TRUE: Q=FALSE, ET=0. IN being FALSE from the start
///   is not a falling edge, so it starts no off-delay.
///
/// PT and ET are 32-bit milliseconds, signed or unsigned as `count` says
/// (ADR-0088). The hidden start_time is i64 microseconds.
/// The hidden state is `TOF_STATE`.
pub fn tof(instance: &mut [u8], cycle_time: i64, count: TimerCount) -> Result<(), Trap> {
    let in_val = read_i32(instance, TIMER_IN)? != 0;
    let pt = read_pt(instance, count)?;
    let state = read_i32(instance, TOF_STATE)?;

    if in_val {
        // IN is TRUE: Q=TRUE, ET=0, stop any timing
        write_i32(instance, TIMER_Q, 1)?;
        write_i32(instance, TIMER_ET, 0)?;
        write_i32(instance, TOF_STATE, TOF_ON)?;
    } else if state == TOF_ON {
        // Falling edge: start timing
        write_i64(instance, TIMER_START_TIME, cycle_time)?;
        write_i32(instance, TOF_STATE, TOF_TIMING)?;
        write_i32(instance, TIMER_ET, 0)?;
        // Q stays TRUE during timing
        write_i32(instance, TIMER_Q, 1)?;
    } else if state == TOF_TIMING {
        // Timing in progress (IN is FALSE)
        let elapsed_ms = elapsed(instance, cycle_time, count)?;
        let et = if elapsed_ms > pt { pt } else { elapsed_ms };
        write_i32(instance, TIMER_ET, et as i32)?;
        if et >= pt {
            write_i32(instance, TIMER_Q, 0)?;
        }
    } else {
        // IN has been FALSE since initialization, so there is no off-delay
        // to time.
        write_i32(instance, TIMER_Q, 0)?;
        write_i32(instance, TIMER_ET, 0)?;
        write_i32(instance, TOF_STATE, TOF_IDLE)?;
    }
    Ok(())
}

/// Executes one scan of the TP (pulse timer) intrinsic.
///
/// # Arguments
/// * `instance` - Mutable slice of the FB instance memory (6 fields * 8 bytes = 48 bytes).
/// * `cycle_time` - Current scan cycle time in microseconds.
///
/// # TP behavior (IEC 61131-3 section 2.5.2.3.3):
/// - When IN rises (FALSE->TRUE) and not already pulsing: Q=TRUE, start timing, ET=0.
/// - While pulsing: ET increments up to PT. When ET >= PT, Q becomes FALSE, pulse ends.
/// - Changes to IN during the pulse are ignored; the pulse always runs for full duration PT.
/// - After the pulse: while IN stays TRUE, ET holds PT and no new pulse
///   starts; once IN is FALSE, ET=0 and the next rising edge starts a pulse.
///
/// PT and ET are 32-bit milliseconds, signed or unsigned as `count` says
/// (ADR-0088). The hidden start_time is i64 microseconds.
/// The hidden state is `TP_STATE`.
pub fn tp(instance: &mut [u8], cycle_time: i64, count: TimerCount) -> Result<(), Trap> {
    let in_val = read_i32(instance, TIMER_IN)? != 0;
    let pt = read_pt(instance, count)?;
    let state = read_i32(instance, TP_STATE)?;

    if state == TP_PULSE {
        // Pulse in progress — ignore IN changes
        let elapsed_ms = elapsed(instance, cycle_time, count)?;
        let et = if elapsed_ms > pt { pt } else { elapsed_ms };
        if et < pt {
            write_i32(instance, TIMER_ET, et as i32)?;
        } else if in_val {
            // Pulse complete with IN TRUE, whether IN has been TRUE all along
            // or rose in this same call: ET holds PT until IN falls.
            write_i32(instance, TIMER_Q, 0)?;
            write_i32(instance, TIMER_ET, et as i32)?;
            write_i32(instance, TP_STATE, TP_HELD)?;
        } else {
            // Pulse complete with IN FALSE
            write_i32(instance, TIMER_Q, 0)?;
            write_i32(instance, TIMER_ET, 0)?;
            write_i32(instance, TP_STATE, TP_IDLE)?;
        }
    } else if !in_val {
        // No pulse and IN is FALSE, so the next TRUE is a rising edge
        write_i32(instance, TIMER_Q, 0)?;
        write_i32(instance, TIMER_ET, 0)?;
        write_i32(instance, TP_STATE, TP_IDLE)?;
    } else if state == TP_IDLE {
        // Rising edge: start pulse
        write_i64(instance, TIMER_START_TIME, cycle_time)?;
        write_i32(instance, TP_STATE, TP_PULSE)?;
        write_i32(instance, TIMER_ET, 0)?;
        write_i32(instance, TIMER_Q, 1)?;
    }
    // else: TP_HELD and IN still TRUE — not a rising edge, so Q stays FALSE
    // and ET holds PT
    Ok(())
}

// =============================================================================
// Bistable Function Blocks (IEC 61131-3 Section 2.5.2.3.1)
// =============================================================================

// --- SR (Set-Reset, Set dominant) field layout ---
const SR_S1: usize = 0;
const SR_R: usize = 1;
const SR_Q1: usize = 2;

/// Number of fields for an SR FB instance.
pub const SR_INSTANCE_FIELDS: usize = 3;

/// Executes one scan of the SR (set-reset, set dominant) intrinsic.
///
/// # SR behavior (IEC 61131-3 section 2.5.2.3.1):
/// Q1 := S1 OR (NOT R AND Q1)
/// Set (S1) dominates: if both S1 and R are TRUE, Q1 is TRUE.
pub fn sr(instance: &mut [u8]) -> Result<(), Trap> {
    let s1 = read_i32(instance, SR_S1)? != 0;
    let r = read_i32(instance, SR_R)? != 0;
    let q1 = read_i32(instance, SR_Q1)? != 0;

    let new_q1 = s1 || (!r && q1);
    write_i32(instance, SR_Q1, i32::from(new_q1))?;

    Ok(())
}

// --- RS (Reset-Set, Reset dominant) field layout ---
const RS_S: usize = 0;
const RS_R1: usize = 1;
const RS_Q1: usize = 2;

/// Number of fields for an RS FB instance.
pub const RS_INSTANCE_FIELDS: usize = 3;

/// Executes one scan of the RS (reset-set, reset dominant) intrinsic.
///
/// # RS behavior (IEC 61131-3 section 2.5.2.3.1):
/// Q1 := NOT R1 AND (S OR Q1)
/// Reset (R1) dominates: if both S and R1 are TRUE, Q1 is FALSE.
pub fn rs(instance: &mut [u8]) -> Result<(), Trap> {
    let s = read_i32(instance, RS_S)? != 0;
    let r1 = read_i32(instance, RS_R1)? != 0;
    let q1 = read_i32(instance, RS_Q1)? != 0;

    let new_q1 = !r1 && (s || q1);
    write_i32(instance, RS_Q1, i32::from(new_q1))?;

    Ok(())
}

// =============================================================================
// Counter Function Blocks (IEC 61131-3 Section 2.5.2.3.3)
// =============================================================================

/// The integer a counter counts in: the type of its `PV` and `CV`.
///
/// Each width of a counter (`CTU_INT`, `CTU_LINT`, ...) has its own
/// `FB_CALL` type id and counts in its own type, so a `CTU_LINT` counts past
/// 32 bits, a `CTU_INT` stops at 32767, and a `CTU_UDINT` reads a preset
/// above 2,147,483,647 as positive. `CTU` counts as `CTU_INT` does. The
/// width of each type id is given by `Intrinsic::of`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterWidth {
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
}

/// A value a counter counts in, read from and written to an instance field.
///
/// Counting saturates at the bounds of the type, as IEC 61131-3 counts only
/// while `CV` is below the type's maximum or above its minimum.
trait CounterValue: Copy + PartialOrd {
    const ZERO: Self;
    fn read(instance: &[u8], field: usize) -> Result<Self, Trap>;
    fn write(self, instance: &mut [u8], field: usize) -> Result<(), Trap>;
    fn up(self) -> Self;
    fn down(self) -> Self;
}

/// Implements [`CounterValue`] for `$t`, read from its first `$bytes` bytes
/// and written as the slot `$slot` holds it: a signed value sign-extended and
/// an unsigned one zero-extended, as a store of the value writes the slot.
macro_rules! counter_value {
    ($t:ty, $bytes:literal, $slot:ty) => {
        impl CounterValue for $t {
            const ZERO: Self = 0;

            fn read(instance: &[u8], field: usize) -> Result<Self, Trap> {
                read_field::<$bytes>(instance, field).map(<$t>::from_le_bytes)
            }

            fn write(self, instance: &mut [u8], field: usize) -> Result<(), Trap> {
                write_field(instance, field, <$slot>::from(self).to_le_bytes())
            }

            fn up(self) -> Self {
                self.saturating_add(1)
            }

            fn down(self) -> Self {
                self.saturating_sub(1)
            }
        }
    };
}

counter_value!(i16, 2, i64);
counter_value!(u16, 2, u64);
counter_value!(i32, 4, i64);
counter_value!(u32, 4, u64);
counter_value!(i64, 8, i64);
counter_value!(u64, 8, u64);

/// Runs `count` at the type `width` names.
macro_rules! at_width {
    ($width:expr, $count:ident, $instance:expr) => {
        match $width {
            CounterWidth::I16 => $count::<i16>($instance),
            CounterWidth::U16 => $count::<u16>($instance),
            CounterWidth::I32 => $count::<i32>($instance),
            CounterWidth::U32 => $count::<u32>($instance),
            CounterWidth::I64 => $count::<i64>($instance),
            CounterWidth::U64 => $count::<u64>($instance),
        }
    };
}

// --- CTU (Count Up) field layout ---
const CTU_CU: usize = 0;
const CTU_R: usize = 1;
const CTU_PV: usize = 2;
const CTU_Q: usize = 3;
const CTU_CV: usize = 4;
const CTU_PREV_CU: usize = 5; // hidden

/// Number of fields (including hidden) for a CTU FB instance.
pub const CTU_INSTANCE_FIELDS: usize = 6;

/// Executes one scan of the CTU (count up) intrinsic, counting in `width`.
///
/// # CTU behavior (IEC 61131-3 section 2.5.2.3.3):
/// - When R is TRUE: CV = 0 (reset takes priority)
/// - On rising edge of CU (and R is FALSE): CV increments by 1
/// - Q = (CV >= PV)
pub fn ctu(instance: &mut [u8], width: CounterWidth) -> Result<(), Trap> {
    at_width!(width, ctu_at, instance)
}

fn ctu_at<T: CounterValue>(instance: &mut [u8]) -> Result<(), Trap> {
    let cu = read_i32(instance, CTU_CU)? != 0;
    let r = read_i32(instance, CTU_R)? != 0;
    let pv = T::read(instance, CTU_PV)?;
    let prev_cu = read_i32(instance, CTU_PREV_CU)? != 0;

    let mut cv = T::read(instance, CTU_CV)?;

    if r {
        cv = T::ZERO;
    } else if cu && !prev_cu {
        cv = cv.up();
    }

    cv.write(instance, CTU_CV)?;
    write_i32(instance, CTU_Q, i32::from(cv >= pv))?;
    write_i32(instance, CTU_PREV_CU, i32::from(cu))?;

    Ok(())
}

// --- CTD (Count Down) field layout ---
const CTD_CD: usize = 0;
const CTD_LD: usize = 1;
const CTD_PV: usize = 2;
const CTD_Q: usize = 3;
const CTD_CV: usize = 4;
const CTD_PREV_CD: usize = 5; // hidden

/// Number of fields (including hidden) for a CTD FB instance.
pub const CTD_INSTANCE_FIELDS: usize = 6;

/// Executes one scan of the CTD (count down) intrinsic, counting in `width`.
///
/// # CTD behavior (IEC 61131-3 section 2.5.2.3.3):
/// - When LD is TRUE: CV = PV (load takes priority)
/// - On rising edge of CD (and LD is FALSE): CV decrements by 1
/// - Q = (CV <= 0)
pub fn ctd(instance: &mut [u8], width: CounterWidth) -> Result<(), Trap> {
    at_width!(width, ctd_at, instance)
}

fn ctd_at<T: CounterValue>(instance: &mut [u8]) -> Result<(), Trap> {
    let cd = read_i32(instance, CTD_CD)? != 0;
    let ld = read_i32(instance, CTD_LD)? != 0;
    let pv = T::read(instance, CTD_PV)?;
    let prev_cd = read_i32(instance, CTD_PREV_CD)? != 0;

    let mut cv = T::read(instance, CTD_CV)?;

    if ld {
        cv = pv;
    } else if cd && !prev_cd {
        cv = cv.down();
    }

    cv.write(instance, CTD_CV)?;
    write_i32(instance, CTD_Q, i32::from(cv <= T::ZERO))?;
    write_i32(instance, CTD_PREV_CD, i32::from(cd))?;

    Ok(())
}

// --- CTUD (Count Up/Down) field layout ---
const CTUD_CU: usize = 0;
const CTUD_CD: usize = 1;
const CTUD_R: usize = 2;
const CTUD_LD: usize = 3;
const CTUD_PV: usize = 4;
const CTUD_QU: usize = 5;
const CTUD_QD: usize = 6;
const CTUD_CV: usize = 7;
const CTUD_PREV_CU: usize = 8; // hidden
const CTUD_PREV_CD: usize = 9; // hidden

/// Number of fields (including hidden) for a CTUD FB instance.
pub const CTUD_INSTANCE_FIELDS: usize = 10;

/// Executes one scan of the CTUD (count up/down) intrinsic, counting in
/// `width`.
///
/// # CTUD behavior (IEC 61131-3 section 2.5.2.3.3):
/// - When R is TRUE: CV = 0 (reset takes priority)
/// - When LD is TRUE (and R is FALSE): CV = PV (load takes priority over counting)
/// - On rising edge of CU: CV increments by 1
/// - On rising edge of CD: CV decrements by 1
/// - QU = (CV >= PV), QD = (CV <= 0)
pub fn ctud(instance: &mut [u8], width: CounterWidth) -> Result<(), Trap> {
    at_width!(width, ctud_at, instance)
}

fn ctud_at<T: CounterValue>(instance: &mut [u8]) -> Result<(), Trap> {
    let cu = read_i32(instance, CTUD_CU)? != 0;
    let cd = read_i32(instance, CTUD_CD)? != 0;
    let r = read_i32(instance, CTUD_R)? != 0;
    let ld = read_i32(instance, CTUD_LD)? != 0;
    let pv = T::read(instance, CTUD_PV)?;
    let prev_cu = read_i32(instance, CTUD_PREV_CU)? != 0;
    let prev_cd = read_i32(instance, CTUD_PREV_CD)? != 0;

    let mut cv = T::read(instance, CTUD_CV)?;

    if r {
        cv = T::ZERO;
    } else if ld {
        cv = pv;
    } else {
        if cu && !prev_cu {
            cv = cv.up();
        }
        if cd && !prev_cd {
            cv = cv.down();
        }
    }

    cv.write(instance, CTUD_CV)?;
    write_i32(instance, CTUD_QU, i32::from(cv >= pv))?;
    write_i32(instance, CTUD_QD, i32::from(cv <= T::ZERO))?;
    write_i32(instance, CTUD_PREV_CU, i32::from(cu))?;
    write_i32(instance, CTUD_PREV_CD, i32::from(cd))?;

    Ok(())
}

// =============================================================================
// R_TRIG (Rising Edge Detector)
// =============================================================================

/// Field indices for R_TRIG instances.
const R_TRIG_CLK: usize = 0;
const R_TRIG_Q: usize = 1;
const R_TRIG_M: usize = 2; // hidden: previous CLK value

/// Total fields per R_TRIG instance (including hidden).
pub const R_TRIG_INSTANCE_FIELDS: usize = 3;

/// Rising edge detector: Q is TRUE for one scan when CLK transitions FALSE→TRUE.
pub fn r_trig(instance: &mut [u8]) -> Result<(), Trap> {
    let clk = read_i32(instance, R_TRIG_CLK)? != 0;
    let m = read_i32(instance, R_TRIG_M)? != 0;

    let q = clk && !m;

    write_i32(instance, R_TRIG_Q, i32::from(q))?;
    write_i32(instance, R_TRIG_M, i32::from(clk))?;

    Ok(())
}

// =============================================================================
// F_TRIG (Falling Edge Detector)
// =============================================================================

/// Field indices for F_TRIG instances.
const F_TRIG_CLK: usize = 0;
const F_TRIG_Q: usize = 1;
const F_TRIG_M: usize = 2; // hidden: table 45's M, or NOT M (see `f_trig`)

/// Total fields per F_TRIG instance (including hidden).
pub const F_TRIG_INSTANCE_FIELDS: usize = 3;

/// Falling edge detector: Q is TRUE for one scan when CLK transitions TRUE→FALSE.
///
/// IEC 61131-3 table 45 declares the block as `Q := NOT CLK AND NOT M;
/// M := NOT CLK;` with `M` starting `FALSE`, so its first execution with CLK
/// `FALSE` is an edge: [`FTrigFirstCall::Edge`]. [`FTrigFirstCall::NoEdge`] is
/// the same block with `M` starting `TRUE`. An instance starts zeroed, so the
/// hidden field holds `M` under `Edge` and `NOT M`, the previous CLK, under
/// `NoEdge`.
pub fn f_trig(instance: &mut [u8], first_call: FTrigFirstCall) -> Result<(), Trap> {
    // The hidden field holds `M` exclusive-or this.
    let inverted = first_call == FTrigFirstCall::NoEdge;
    let clk = read_i32(instance, F_TRIG_CLK)? != 0;
    let m = (read_i32(instance, F_TRIG_M)? != 0) != inverted;

    let q = !clk && !m;
    let m = !clk;

    write_i32(instance, F_TRIG_Q, i32::from(q))?;
    write_i32(instance, F_TRIG_M, i32::from(m != inverted))?;

    Ok(())
}

#[cfg(test)]
mod counter_tests {
    use super::*;
    use spec_test_macro::spec_test;

    /// An instance of `fields` fields, all zero but the `CV` field
    /// `cv_field`, which holds `cv`.
    fn counter_at<T: CounterValue>(fields: usize, cv_field: usize, cv: T) -> Vec<u8> {
        let mut instance = vec![0u8; fields * FIELD_SIZE];
        cv.write(&mut instance, cv_field).unwrap();
        instance
    }

    #[spec_test(REQ_CW_vm_002)]
    #[test]
    fn ctu_when_lint_cv_at_largest_dint_then_counts_past_it() {
        let mut instance = counter_at(CTU_INSTANCE_FIELDS, CTU_CV, i64::from(i32::MAX));
        write_i32(&mut instance, CTU_CU, 1).unwrap();

        ctu(&mut instance, CounterWidth::I64).unwrap();

        assert_eq!(
            i64::read(&instance, CTU_CV).unwrap(),
            i64::from(i32::MAX) + 1
        );
    }

    #[spec_test(REQ_CW_vm_002)]
    #[test]
    fn ctu_when_udint_preset_above_largest_dint_then_q_false() {
        let mut instance = vec![0u8; CTU_INSTANCE_FIELDS * FIELD_SIZE];
        3_000_000_000u32.write(&mut instance, CTU_PV).unwrap();

        ctu(&mut instance, CounterWidth::U32).unwrap();

        assert_eq!(read_i32(&instance, CTU_Q).unwrap(), 0);
    }

    #[spec_test(REQ_CW_vm_003)]
    #[test]
    fn ctu_when_udint_cv_at_maximum_then_stays_there() {
        let mut instance = counter_at(CTU_INSTANCE_FIELDS, CTU_CV, u32::MAX);
        write_i32(&mut instance, CTU_CU, 1).unwrap();

        ctu(&mut instance, CounterWidth::U32).unwrap();

        assert_eq!(u32::read(&instance, CTU_CV).unwrap(), u32::MAX);
    }

    #[spec_test(REQ_CW_vm_003)]
    #[test]
    fn ctd_when_ulint_cv_at_zero_then_stays_zero_and_q_true() {
        let mut instance = counter_at(CTD_INSTANCE_FIELDS, CTD_CV, 0u64);
        write_i32(&mut instance, CTD_CD, 1).unwrap();

        ctd(&mut instance, CounterWidth::U64).unwrap();

        assert_eq!(u64::read(&instance, CTD_CV).unwrap(), 0);
        assert_eq!(read_i32(&instance, CTD_Q).unwrap(), 1);
    }

    #[spec_test(REQ_CW_vm_004)]
    #[test]
    fn ctd_when_dint_cv_counts_below_zero_then_field_holds_it_sign_extended() {
        let mut instance = vec![0u8; CTD_INSTANCE_FIELDS * FIELD_SIZE];
        write_i32(&mut instance, CTD_CD, 1).unwrap();

        ctd(&mut instance, CounterWidth::I32).unwrap();

        assert_eq!(read_i64(&instance, CTD_CV).unwrap(), -1);
    }

    #[spec_test(REQ_CW_vm_004)]
    #[test]
    fn ctu_when_udint_cv_at_maximum_then_field_holds_it_zero_extended() {
        let mut instance = counter_at(CTU_INSTANCE_FIELDS, CTU_CV, u32::MAX);

        ctu(&mut instance, CounterWidth::U32).unwrap();

        assert_eq!(read_i64(&instance, CTU_CV).unwrap(), i64::from(u32::MAX));
    }

    #[spec_test(REQ_CW_vm_002)]
    #[test]
    fn ctud_when_ulint_loads_preset_above_largest_lint_then_cv_holds_it() {
        let mut instance = vec![0u8; CTUD_INSTANCE_FIELDS * FIELD_SIZE];
        write_i32(&mut instance, CTUD_LD, 1).unwrap();
        u64::MAX.write(&mut instance, CTUD_PV).unwrap();

        ctud(&mut instance, CounterWidth::U64).unwrap();

        assert_eq!(u64::read(&instance, CTUD_CV).unwrap(), u64::MAX);
        assert_eq!(read_i32(&instance, CTUD_QU).unwrap(), 1);
        assert_eq!(read_i32(&instance, CTUD_QD).unwrap(), 0);
    }

    #[spec_test(REQ_CW_vm_005)]
    #[test]
    fn ctu_when_int_cv_at_maximum_then_stays_there_and_q_from_preset() {
        let mut instance = counter_at(CTU_INSTANCE_FIELDS, CTU_CV, i16::MAX);
        write_i32(&mut instance, CTU_CU, 1).unwrap();
        i16::MAX.write(&mut instance, CTU_PV).unwrap();

        ctu(&mut instance, CounterWidth::I16).unwrap();

        assert_eq!(read_i64(&instance, CTU_CV).unwrap(), i64::from(i16::MAX));
        assert_eq!(read_i32(&instance, CTU_Q).unwrap(), 1);
    }

    #[spec_test(REQ_CW_vm_005)]
    #[test]
    fn ctd_when_int_cv_at_minimum_then_stays_there() {
        let mut instance = counter_at(CTD_INSTANCE_FIELDS, CTD_CV, i16::MIN);
        write_i32(&mut instance, CTD_CD, 1).unwrap();

        ctd(&mut instance, CounterWidth::I16).unwrap();

        assert_eq!(read_i64(&instance, CTD_CV).unwrap(), i64::from(i16::MIN));
        assert_eq!(read_i32(&instance, CTD_Q).unwrap(), 1);
    }

    #[spec_test(REQ_CW_vm_005)]
    #[test]
    fn ctud_when_int_cv_at_bounds_then_saturates_both_ways() {
        let mut instance = counter_at(CTUD_INSTANCE_FIELDS, CTUD_CV, i16::MAX);
        write_i32(&mut instance, CTUD_CU, 1).unwrap();

        ctud(&mut instance, CounterWidth::I16).unwrap();

        assert_eq!(read_i64(&instance, CTUD_CV).unwrap(), i64::from(i16::MAX));

        let mut instance = counter_at(CTUD_INSTANCE_FIELDS, CTUD_CV, i16::MIN);
        write_i32(&mut instance, CTUD_CD, 1).unwrap();

        ctud(&mut instance, CounterWidth::I16).unwrap();

        assert_eq!(read_i64(&instance, CTUD_CV).unwrap(), i64::from(i16::MIN));
        assert_eq!(read_i32(&instance, CTUD_QD).unwrap(), 1);
    }

    #[spec_test(REQ_CW_vm_005)]
    #[test]
    fn ctd_when_int_loads_minimum_preset_then_cv_holds_it() {
        let mut instance = vec![0u8; CTD_INSTANCE_FIELDS * FIELD_SIZE];
        write_i32(&mut instance, CTD_LD, 1).unwrap();
        i16::MIN.write(&mut instance, CTD_PV).unwrap();

        ctd(&mut instance, CounterWidth::I16).unwrap();

        assert_eq!(read_i64(&instance, CTD_CV).unwrap(), i64::from(i16::MIN));
    }

    #[spec_test(REQ_CW_vm_006)]
    #[test]
    fn ctu_when_word_cv_at_maximum_then_stays_there_and_q_from_preset() {
        let mut instance = counter_at(CTU_INSTANCE_FIELDS, CTU_CV, u16::MAX);
        write_i32(&mut instance, CTU_CU, 1).unwrap();
        u16::MAX.write(&mut instance, CTU_PV).unwrap();

        ctu(&mut instance, CounterWidth::U16).unwrap();

        assert_eq!(read_i64(&instance, CTU_CV).unwrap(), i64::from(u16::MAX));
        assert_eq!(read_i32(&instance, CTU_Q).unwrap(), 1);
    }

    #[spec_test(REQ_CW_vm_006)]
    #[test]
    fn ctu_when_word_preset_above_largest_int_then_q_false() {
        let mut instance = counter_at(CTU_INSTANCE_FIELDS, CTU_CV, 40_000u16);
        50_000u16.write(&mut instance, CTU_PV).unwrap();

        ctu(&mut instance, CounterWidth::U16).unwrap();

        assert_eq!(read_i32(&instance, CTU_Q).unwrap(), 0);
    }

    #[spec_test(REQ_CW_vm_006)]
    #[test]
    fn ctd_when_word_cv_at_zero_then_stays_there_and_q_true() {
        let mut instance = vec![0u8; CTD_INSTANCE_FIELDS * FIELD_SIZE];
        write_i32(&mut instance, CTD_CD, 1).unwrap();

        ctd(&mut instance, CounterWidth::U16).unwrap();

        assert_eq!(read_i64(&instance, CTD_CV).unwrap(), 0);
        assert_eq!(read_i32(&instance, CTD_Q).unwrap(), 1);
    }

    #[spec_test(REQ_CW_vm_006)]
    #[test]
    fn ctud_when_word_loads_largest_word_then_cv_holds_it_zero_extended() {
        let mut instance = vec![0u8; CTUD_INSTANCE_FIELDS * FIELD_SIZE];
        write_i32(&mut instance, CTUD_LD, 1).unwrap();
        u16::MAX.write(&mut instance, CTUD_PV).unwrap();

        ctud(&mut instance, CounterWidth::U16).unwrap();

        assert_eq!(read_i64(&instance, CTUD_CV).unwrap(), i64::from(u16::MAX));
        assert_eq!(read_i32(&instance, CTUD_QU).unwrap(), 1);
    }

    #[spec_test(REQ_CW_vm_004)]
    #[test]
    fn ctd_when_int_cv_counts_below_zero_then_field_holds_it_sign_extended() {
        let mut instance = vec![0u8; CTD_INSTANCE_FIELDS * FIELD_SIZE];
        write_i32(&mut instance, CTD_CD, 1).unwrap();

        ctd(&mut instance, CounterWidth::I16).unwrap();

        assert_eq!(read_i64(&instance, CTD_CV).unwrap(), -1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_i32_when_field_past_instance_then_data_region_out_of_bounds() {
        let instance = [0u8; FIELD_SIZE];

        assert_eq!(read_i32(&instance, 1), Err(Trap::DataRegionOutOfBounds(8)));
    }

    #[test]
    fn read_i64_when_field_partly_past_instance_then_data_region_out_of_bounds() {
        let instance = [0u8; FIELD_SIZE + 4];

        assert_eq!(read_i64(&instance, 1), Err(Trap::DataRegionOutOfBounds(8)));
    }

    #[test]
    fn write_i32_when_negative_then_sign_extended_as_a_slot() {
        let mut instance = [0u8; FIELD_SIZE];

        write_i32(&mut instance, 0, -1).unwrap();

        assert_eq!(instance, [0xFF; FIELD_SIZE]);
    }

    #[test]
    fn write_i32_when_positive_then_upper_bytes_zero() {
        let mut instance = [0xFFu8; FIELD_SIZE];

        write_i32(&mut instance, 0, 1).unwrap();

        assert_eq!(instance, [1, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn write_i32_when_field_partly_past_instance_then_data_region_out_of_bounds() {
        let mut instance = [0u8; FIELD_SIZE + 4];

        assert_eq!(
            write_i32(&mut instance, 1, 7),
            Err(Trap::DataRegionOutOfBounds(8))
        );
    }

    #[test]
    fn write_i64_when_field_past_instance_then_data_region_out_of_bounds() {
        let mut instance = [0u8; FIELD_SIZE];

        assert_eq!(
            write_i64(&mut instance, 1, 7),
            Err(Trap::DataRegionOutOfBounds(8))
        );
    }

    #[test]
    fn ton_when_instance_shorter_than_timer_then_data_region_out_of_bounds() {
        let mut instance = [0u8; FIELD_SIZE];

        assert_eq!(
            ton(&mut instance, 0, TimerCount::Signed),
            Err(Trap::DataRegionOutOfBounds(8))
        );
    }

    #[test]
    fn ctu_when_instance_shorter_than_counter_then_data_region_out_of_bounds() {
        let mut instance = [0u8; 2 * FIELD_SIZE];

        assert_eq!(
            ctu(&mut instance, CounterWidth::I64),
            Err(Trap::DataRegionOutOfBounds(16))
        );
    }

    #[test]
    fn counter_value_write_when_u32_then_upper_bytes_zero() {
        let mut instance = [0xFFu8; FIELD_SIZE];

        u32::MAX.write(&mut instance, 0).unwrap();

        assert_eq!(instance, [0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]);
    }

    #[test]
    fn r_trig_when_clk_rises_then_q_true() {
        let mut instance = [0u8; R_TRIG_INSTANCE_FIELDS * FIELD_SIZE];
        write_i32(&mut instance, R_TRIG_CLK, 1).unwrap();

        r_trig(&mut instance).unwrap();

        assert_eq!(read_i32(&instance, R_TRIG_Q), Ok(1));
    }

    /// `Q` after each of `clks`, run in order through one zeroed F_TRIG.
    fn f_trig_q(first_call: FTrigFirstCall, clks: &[i32]) -> Vec<i32> {
        let mut instance = [0u8; F_TRIG_INSTANCE_FIELDS * FIELD_SIZE];
        clks.iter()
            .map(|clk| {
                write_i32(&mut instance, F_TRIG_CLK, *clk).unwrap();
                f_trig(&mut instance, first_call).unwrap();
                read_i32(&instance, F_TRIG_Q).unwrap()
            })
            .collect()
    }

    #[test]
    fn f_trig_when_edge_and_first_call_clk_false_then_q_true_once() {
        assert_eq!(f_trig_q(FTrigFirstCall::Edge, &[0, 0]), vec![1, 0]);
    }

    #[test]
    fn f_trig_when_no_edge_and_first_call_clk_false_then_q_false() {
        assert_eq!(f_trig_q(FTrigFirstCall::NoEdge, &[0, 0]), vec![0, 0]);
    }

    #[test]
    fn f_trig_when_either_alternative_and_clk_true_then_false_then_q_true_on_fall() {
        for first_call in [FTrigFirstCall::Edge, FTrigFirstCall::NoEdge] {
            assert_eq!(f_trig_q(first_call, &[1, 0, 0, 1, 0]), vec![0, 1, 0, 0, 1]);
        }
    }

    /// The hidden field under `NoEdge` holds the previous CLK, as F_TRIG's
    /// did before the policy, so an instance carried over from a program
    /// compiled then behaves the same.
    #[test]
    fn f_trig_when_no_edge_then_hidden_field_holds_previous_clk() {
        let mut instance = [0u8; F_TRIG_INSTANCE_FIELDS * FIELD_SIZE];
        for clk in [1, 0, 1] {
            write_i32(&mut instance, F_TRIG_CLK, clk).unwrap();
            f_trig(&mut instance, FTrigFirstCall::NoEdge).unwrap();
            assert_eq!(read_i32(&instance, F_TRIG_M), Ok(clk));
        }
    }
}
