//! The recent history of a program's variables
//! (`specs/design/variable-history.md` §2).

use std::collections::{HashMap, VecDeque};
use std::num::NonZeroUsize;
use std::time::Duration;

use ironplc_container::{Container, Slot, VarIndex};
use ironplc_vm::VariableView;

use crate::chart_number::ChartNumber;
use crate::error::AccessError;
use crate::variable::Variable;
use crate::variables::Variables;
use crate::ValueType;

/// The most bytes the recorded slots take (REQ-VH-vm-variables-021).
const MAX_SLOT_BYTES: usize = 16 * 1024 * 1024;

/// The number of a scan, as the program counts them: the first one is 1, and
/// 0 stands for the values the program starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScanNumber(u64);

impl ScanNumber {
    /// The scan with the number `raw`.
    pub const fn new(raw: u64) -> Self {
        ScanNumber(raw)
    }

    /// The number itself.
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// A scan a [`History`] holds the values of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordedScan {
    pub scan: ScanNumber,
    /// The program time the scan ran at.
    pub program_time: Duration,
}

/// What a variable held at the end of a recorded scan.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    /// The first recorded scan at whose end the variable held the value.
    pub scan: ScanNumber,
    /// The number a chart draws the value at, or `None` for a value that has
    /// none, where a chart has a gap.
    pub number: Option<ChartNumber>,
    /// The text of the value.
    pub text: String,
}

/// The values the variables of a program had at the end of its last scans.
///
/// It covers the variables [`Variables::iter`] lists whose value is in their
/// slot, so no string, structure, array or function block. Recording copies
/// the slots and decodes nothing. It belongs to one run of one container: a
/// program that starts over needs a new one.
pub struct History {
    variables: Variables,
    /// The variables whose slots a scan copies. A variable's position is its
    /// column.
    indices: Vec<VarIndex>,
    /// The column of each variable.
    columns: HashMap<VarIndex, usize>,
    capacity: NonZeroUsize,
    /// The recorded scans, oldest first.
    rows: VecDeque<Row>,
}

/// A recorded scan and what each column's slot held at its end.
struct Row {
    recorded: RecordedScan,
    slots: Vec<Slot>,
}

impl History {
    /// The number of scans to keep when nothing calls for another.
    pub const DEFAULT_SCANS: NonZeroUsize = match NonZeroUsize::new(200) {
        Some(scans) => scans,
        None => NonZeroUsize::MIN,
    };

    /// An empty history of the variables of `container`, which keeps the last
    /// `scans` scans, or fewer if they would not fit
    /// ([`capacity`](Self::capacity)).
    ///
    /// [`AccessError::NoDebugSection`] for a container without a debug
    /// section, whose variables have no names.
    pub fn new(container: &Container, scans: NonZeroUsize) -> Result<History, AccessError> {
        let variables = Variables::new(container)?;
        let indices: Vec<VarIndex> = variables
            .iter()
            .filter(|variable| is_in_slot(variable))
            .map(Variable::var_index)
            .collect();
        let row_bytes = indices.len().max(1) * size_of::<Slot>();
        Ok(History {
            columns: indices.iter().copied().zip(0..).collect(),
            capacity: NonZeroUsize::new(MAX_SLOT_BYTES / row_bytes)
                .map_or(NonZeroUsize::MIN, |fitting| fitting.min(scans)),
            rows: VecDeque::new(),
            variables,
            indices,
        })
    }

    /// The most scans it keeps: as many as it was created for, or as many of
    /// them as fit in 16 MiB (REQ-VH-vm-variables-020,
    /// REQ-VH-vm-variables-021).
    pub fn capacity(&self) -> NonZeroUsize {
        self.capacity
    }

    /// Records the values `vm` holds as those at the end of `scan`, which ran
    /// at `program_time`.
    ///
    /// `vm` runs the container the history was created for, and `scan` is
    /// later than any recorded before. One that is not is left out, so what a
    /// history holds is always in order. Recording never fails and changes
    /// nothing in the VM (REQ-VH-vm-variables-005).
    pub fn record(&mut self, vm: &impl VariableView, scan: ScanNumber, program_time: Duration) {
        let newest = self.rows.back();
        if newest.is_some_and(|newest| newest.recorded.scan >= scan) {
            return;
        }
        // The oldest scan makes room for this one, so a history that has all
        // its scans allocates nothing more.
        let oldest = (self.rows.len() == self.capacity.get())
            .then(|| self.rows.pop_front())
            .flatten();
        let mut slots =
            oldest.map_or_else(|| Vec::with_capacity(self.indices.len()), |row| row.slots);
        slots.clear();
        // A VM that runs the container has a slot for each variable the
        // container names.
        slots.extend(
            self.indices
                .iter()
                .map(|index| Slot::from_u64(vm.read_variable_raw(*index).unwrap_or_default())),
        );
        self.rows.push_back(Row {
            recorded: RecordedScan { scan, program_time },
            slots,
        });
    }

    /// The recorded scans after `after`, or all of them for `None`, oldest
    /// first (REQ-VH-vm-variables-006).
    pub fn scans(&self, after: Option<ScanNumber>) -> impl Iterator<Item = RecordedScan> + '_ {
        self.rows
            .range(self.first_after(after)..)
            .map(|row| row.recorded)
    }

    /// What changed after scan `after`, or in every recorded scan for `None`:
    /// a [`Point`] for the oldest recorded scan, and one for each at whose end
    /// `variable` held another value than at the end of the recorded scan
    /// before it (REQ-VH-vm-variables-002). Oldest first, and nothing for a
    /// variable the history does not cover.
    ///
    /// With `after`, only the points of later scans
    /// (REQ-VH-vm-variables-004).
    pub fn changes<'a>(
        &'a self,
        variable: &'a Variable,
        after: Option<ScanNumber>,
    ) -> impl Iterator<Item = Point> + 'a {
        let index = variable.var_index();
        let column = self.columns.get(&index).copied();
        let slot = move |row: &Row| row.slots.get(column?).copied();
        let text = move |slot| self.variables.render_slot(index, slot).text;
        let first = self.first_after(after);
        let mut before = first
            .checked_sub(1)
            .and_then(|position| slot(self.rows.get(position)?))
            .map(text);
        self.rows.range(first..).filter_map(move |row| {
            // The texts are compared and not the slots, which can differ in
            // bits the declared type does not have.
            let slot = slot(row)?;
            let now = text(slot);
            let changed = before.as_ref() != Some(&now);
            before = Some(now.clone());
            changed.then(|| Point {
                scan: row.recorded.scan,
                number: ChartNumber::of_slot(variable, slot),
                text: now,
            })
        })
    }

    /// The position of the oldest recorded scan after `after`. When there is
    /// none, the number of recorded scans.
    fn first_after(&self, after: Option<ScanNumber>) -> usize {
        after.map_or(0, |after| {
            self.rows.partition_point(|row| row.recorded.scan <= after)
        })
    }
}

/// Whether the whole value of `variable` is in its slot.
fn is_in_slot(variable: &Variable) -> bool {
    !matches!(
        variable.value_type(),
        None | Some(ValueType::String { .. } | ValueType::WString { .. })
    )
}
