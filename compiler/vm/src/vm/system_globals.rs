//! The system variables a container declares: the uptime and the time of day,
//! which the VM writes before each scan.
//!
//! The header's flags say which of them the container has. They take the
//! first variable slots, the uptime's two before the time of day's one.

use core::time::Duration;

use ironplc_container::{
    Container, Slot, VarIndex, FLAG_HAS_SYSTEM_TIME_OF_DAY, FLAG_HAS_SYSTEM_UPTIME,
};

use super::VmRunning;
use crate::clock::whole_micros;
use crate::error::Trap;

/// The number of variable slots the system uptime variables occupy:
/// `__SYSTEM_UP_TIME` at index 0 and `__SYSTEM_UP_LTIME` at index 1.
const UPTIME_VARIABLE_COUNT: u16 = 2;

/// Microseconds in a day of 24 hours.
const DAY_US: u64 = 24 * 60 * 60 * 1_000_000;

fn has_uptime(container: &Container) -> bool {
    container.header.flags & FLAG_HAS_SYSTEM_UPTIME != 0
}

/// The slot of `__SYSTEM_TIME_OF_DAY`, if the container declares it: the
/// first one after the uptime variables.
fn time_of_day_slot(container: &Container) -> Option<u16> {
    if container.header.flags & FLAG_HAS_SYSTEM_TIME_OF_DAY == 0 {
        return None;
    }
    Some(if has_uptime(container) {
        UPTIME_VARIABLE_COUNT
    } else {
        0
    })
}

/// Validates that a container declaring system variables has slots for them.
///
/// The flags promise that the variables occupy the first slots, which every
/// scan writes before running tasks. The flags are read from the container
/// file, so nothing else guarantees the promise holds. Both the declared
/// variable count and the embedder's buffer backing the variables must hold
/// the slots; the scan writes to the buffer.
pub(super) fn validate(container: &Container, var_capacity: usize) -> Result<(), Trap> {
    let required = match time_of_day_slot(container) {
        Some(slot) => slot + 1,
        None if has_uptime(container) => UPTIME_VARIABLE_COUNT,
        None => 0,
    };
    let available = container
        .header
        .num_variables
        .min(var_capacity.min(u16::MAX as usize) as u16);
    if available < required {
        return Err(Trap::VariableTableTooSmall {
            required,
            available,
        });
    }
    Ok(())
}

impl VmRunning<'_> {
    /// Sets the time of day, as the time since midnight, at which the uptime
    /// was zero. The VM reads no clock: the time of day a scan sees in
    /// `__SYSTEM_TIME_OF_DAY` is this plus the scan's uptime, and starts
    /// again at midnight every 24 hours. Until the host sets it, it is
    /// midnight, so a host that simulates time gets the same run every time.
    ///
    /// A `time_of_day` of 24 hours or more is taken modulo 24 hours.
    pub fn set_start_time_of_day(&mut self, time_of_day: Duration) {
        self.start_time_of_day_us = whole_micros(time_of_day) % DAY_US;
    }

    /// Records the uptime this scan cycle runs against and writes the system
    /// variables the loaded container declares, before task execution. Shared
    /// by `run_round`, `run_task` and `run_round_debug` so both the recording
    /// and the writing live in exactly one place.
    ///
    /// The recording happens before the flag check: the program only *sees* the
    /// uptime when it was compiled with the globals, but the VM knows it either
    /// way, which is what [`uptime`](Self::uptime) reports.
    pub(super) fn set_uptime(&mut self, uptime_us: u64) {
        self.uptime = Duration::from_micros(uptime_us);
        // `Vm::load` rejected any container whose variable buffer cannot hold
        // the slots (`validate`), so no store can fail; the results are
        // discarded rather than unwrapped so this path has no panic.
        if has_uptime(self.container) {
            let time_ms = (uptime_us / 1000) as i64;
            // An `LTIME` counts nanoseconds under every behavior policy
            // (ADR-0087), signed or not, so the VM writes it the same way
            // whatever the program was compiled under.
            let time_ns = uptime_us.saturating_mul(1000) as i64;
            // __SYSTEM_UP_TIME at VarIndex(0): i32 milliseconds (wrapping)
            let _ = self
                .variables
                .store(VarIndex::new(0), Slot::from_i32(time_ms as i32));
            // __SYSTEM_UP_LTIME at VarIndex(1): i64 nanoseconds (non-wrapping)
            let _ = self
                .variables
                .store(VarIndex::new(1), Slot::from_i64(time_ns));
        }
        if let Some(slot) = time_of_day_slot(self.container) {
            // Each term is under a day, so the sum cannot overflow, and a
            // day of milliseconds fits i32.
            let time_of_day_us = (self.start_time_of_day_us + uptime_us % DAY_US) % DAY_US;
            let _ = self.variables.store(
                VarIndex::new(slot),
                Slot::from_i32((time_of_day_us / 1000) as i32),
            );
        }
    }
}
