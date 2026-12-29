//! Fuel: the host's deterministic limit on how long a program runs. Each
//! taken jump and each call spends one unit (see
//! `specs/design/vm-instruction-tank.md`).

/// The fuel that remains of what the host set, or none when the limit is off.
///
/// The dispatch loop does not see this type. It spends from a plain `u64`
/// counter that [`counter`](Self::counter) hands it for one run, and the VM
/// stores the counter back with [`settle`](Self::settle) when the run ends,
/// whether it completed, paused or trapped. Keeping the `Option` out of the
/// loop keeps the per-instruction check to one comparison and one decrement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FuelTank {
    remaining: Option<u64>,
}

impl FuelTank {
    /// Replaces the remaining fuel; `None` turns the limit off.
    pub(crate) fn set(&mut self, remaining: Option<u64>) {
        self.remaining = remaining;
    }

    /// The remaining fuel, or `None` when the limit is off.
    pub(crate) fn remaining(&self) -> Option<u64> {
        self.remaining
    }

    /// The counter one run of the dispatch loop spends from.
    ///
    /// An off limit runs on `u64::MAX`: at a billion jumps a second one run
    /// would take over 500 years to spend it, so the check never fires, and
    /// the loop needs no second branch for "off".
    #[inline(always)]
    pub(crate) fn counter(&self) -> u64 {
        self.remaining.unwrap_or(u64::MAX)
    }

    /// Records what is left of [`counter`](Self::counter) after a run.
    ///
    /// An off limit stays off: what the run spent from `u64::MAX` is
    /// discarded, so the next run starts from `u64::MAX` again.
    #[inline(always)]
    pub(crate) fn settle(&mut self, counter: u64) {
        if self.remaining.is_some() {
            self.remaining = Some(counter);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FuelTank;

    #[test]
    fn counter_when_off_then_max() {
        let tank = FuelTank::default();
        assert_eq!(tank.counter(), u64::MAX);
    }

    #[test]
    fn settle_when_off_then_stays_off() {
        let mut tank = FuelTank::default();
        tank.settle(5);
        assert_eq!(tank.remaining(), None);
        assert_eq!(tank.counter(), u64::MAX);
    }

    #[test]
    fn settle_when_on_then_records_counter() {
        let mut tank = FuelTank::default();
        tank.set(Some(10));
        assert_eq!(tank.counter(), 10);
        tank.settle(3);
        assert_eq!(tank.remaining(), Some(3));
    }

    #[test]
    fn set_when_none_then_turns_off() {
        let mut tank = FuelTank::default();
        tank.set(Some(10));
        tank.set(None);
        assert_eq!(tank.remaining(), None);
    }
}
