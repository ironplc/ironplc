//! The instruction budget: how many more instructions the host lets the VM
//! execute (see `specs/design/vm-instruction-budget.md`).

/// The remaining instruction budget the host set, or none.
///
/// The dispatch loop does not see this type. It spends from a plain `u64`
/// counter that [`counter`](Self::counter) hands it for one run, and the VM
/// stores the counter back with [`settle`](Self::settle) when the run ends,
/// whether it completed, paused or trapped. Keeping the `Option` out of the
/// loop keeps the per-instruction check to one comparison and one decrement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct InstructionBudget {
    remaining: Option<u64>,
}

impl InstructionBudget {
    /// Replaces the remaining budget; `None` turns it off.
    pub(crate) fn set(&mut self, remaining: Option<u64>) {
        self.remaining = remaining;
    }

    /// The remaining budget, or `None` when it is off.
    pub(crate) fn remaining(&self) -> Option<u64> {
        self.remaining
    }

    /// The counter one run of the dispatch loop spends from.
    ///
    /// An off budget runs on `u64::MAX`: at a billion instructions a second
    /// one run would take over 500 years to spend it, so the loop's check
    /// never fires, and the loop needs no second branch for "off".
    #[inline(always)]
    pub(crate) fn counter(&self) -> u64 {
        self.remaining.unwrap_or(u64::MAX)
    }

    /// Records what is left of [`counter`](Self::counter) after a run.
    ///
    /// An off budget stays off: what the run spent from `u64::MAX` is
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
    use super::InstructionBudget;

    #[test]
    fn counter_when_off_then_max() {
        let budget = InstructionBudget::default();
        assert_eq!(budget.counter(), u64::MAX);
    }

    #[test]
    fn settle_when_off_then_stays_off() {
        let mut budget = InstructionBudget::default();
        budget.settle(5);
        assert_eq!(budget.remaining(), None);
        assert_eq!(budget.counter(), u64::MAX);
    }

    #[test]
    fn settle_when_on_then_records_counter() {
        let mut budget = InstructionBudget::default();
        budget.set(Some(10));
        assert_eq!(budget.counter(), 10);
        budget.settle(3);
        assert_eq!(budget.remaining(), Some(3));
    }

    #[test]
    fn set_when_none_then_turns_off() {
        let mut budget = InstructionBudget::default();
        budget.set(Some(10));
        budget.set(None);
        assert_eq!(budget.remaining(), None);
    }
}
