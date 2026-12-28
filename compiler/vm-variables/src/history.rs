//! The recent history of a program's variables
//! (`specs/design/variable-history.md` §2).

use std::collections::{HashMap, VecDeque};
use std::num::NonZeroUsize;
use std::time::Duration;

use ironplc_container::{Container, Slot, VarIndex};
use ironplc_vm::VariableView;

use crate::chart_number::ChartNumber;
use crate::error::AccessError;
use crate::string_contents::{ContentNumber, StringContents};
use crate::variable::Variable;
use crate::variables::Variables;

/// The most bytes the recorded slots and string numbers take
/// (REQ-VH-vm-variables-021).
const MAX_ROW_BYTES: usize = 16 * 1024 * 1024;

/// The most bytes the recorded string contents take
/// (REQ-VH-vm-variables-022).
const MAX_CONTENT_BYTES: usize = 16 * 1024 * 1024;

/// The number of a scan, as the program counts them: the first one is 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScanNumber(u64);

impl ScanNumber {
    /// Stands for the values the program starts with.
    pub const INITIAL_VALUES: ScanNumber = ScanNumber(0);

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

/// What a variable holds now, whether or not a scan has recorded it.
#[derive(Clone, Debug, PartialEq)]
pub struct CurrentValue {
    /// The number a chart draws the value at, or `None` for a value that has
    /// none.
    pub number: Option<ChartNumber>,
    /// The text of the value.
    pub text: String,
}

/// The values the variables of a program had at the end of its last scans.
///
/// It covers the variables [`Variables::iter`] lists whose type
/// [`Variable::read`] supports, so no structure, array or function block.
/// Recording copies what the variables hold and decodes nothing. It belongs to
/// one run of one container: a program that starts over needs a new one.
pub struct History {
    variables: Variables,
    /// The variables whose value is in their slot, which a scan copies.
    indices: Vec<VarIndex>,
    /// The string variables, with the contents they had.
    strings: Vec<StringContents>,
    /// Where a row holds each variable.
    columns: HashMap<VarIndex, Column>,
    capacity: NonZeroUsize,
    /// The recorded scans, oldest first.
    rows: VecDeque<Row>,
}

/// Where a [`Row`] holds a variable.
#[derive(Clone, Copy)]
enum Column {
    /// The position in `slots`, and in the `indices` of the history.
    Slot(usize),
    /// The position in `contents`, and in the `strings` of the history.
    Content(usize),
}

/// A recorded scan and what the variables held at its end.
struct Row {
    recorded: RecordedScan,
    slots: Vec<Slot>,
    contents: Vec<ContentNumber>,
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
        let strings: Vec<StringContents> =
            variables.iter().filter_map(StringContents::new).collect();
        let indices: Vec<VarIndex> = variables
            .iter()
            .filter(|variable| variable.value_type().is_some() && variable.char_width().is_none())
            .map(Variable::var_index)
            .collect();
        let row_bytes =
            indices.len() * size_of::<Slot>() + strings.len() * size_of::<ContentNumber>();
        let slot_columns = indices.iter().copied().zip((0..).map(Column::Slot));
        let content_columns = strings
            .iter()
            .map(|string| string.variable().var_index())
            .zip((0..).map(Column::Content));
        Ok(History {
            columns: slot_columns.chain(content_columns).collect(),
            capacity: NonZeroUsize::new(MAX_ROW_BYTES / row_bytes.max(1))
                .map_or(NonZeroUsize::MIN, |fitting| fitting.min(scans)),
            rows: VecDeque::new(),
            variables,
            indices,
            strings,
        })
    }

    /// The most scans it keeps: as many as it was created for, or as many of
    /// them as fit in 16 MiB (REQ-VH-vm-variables-020,
    /// REQ-VH-vm-variables-021).
    ///
    /// It keeps fewer while the contents of the strings would take more than
    /// another 16 MiB, but always the newest (REQ-VH-vm-variables-022).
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
        // The strings come first, so that a content only the oldest scan holds
        // keeps its number (REQ-VH-vm-variables-019).
        let data_region = vm.data_region();
        let contents: Vec<ContentNumber> = self
            .strings
            .iter_mut()
            .map(|string| string.record(data_region, scan))
            .collect();
        // The slots of a dropped scan are used again, so a history that has
        // all its scans allocates no more of them.
        let mut slots = Vec::new();
        while self.rows.len() == self.capacity.get() || self.content_bytes() > MAX_CONTENT_BYTES {
            let Some(oldest) = self.rows.pop_front() else {
                break;
            };
            for string in &mut self.strings {
                string.forget_until(oldest.recorded.scan);
            }
            slots = oldest.slots;
        }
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
            contents,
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
        let first = self.first_after(after);
        let mut before = first
            .checked_sub(1)
            .and_then(|position| self.value(variable, self.rows.get(position)?));
        self.rows.range(first..).filter_map(move |row| {
            // The values are compared and not the slots, which can differ in
            // bits the declared type does not have.
            let now = self.value(variable, row)?;
            let changed = before.as_ref() != Some(&now);
            before = Some(now.clone());
            let (number, text) = now;
            changed.then_some(Point {
                scan: row.recorded.scan,
                number,
                text,
            })
        })
    }

    /// The value `vm` holds for `variable` now.
    ///
    /// A string whose content no recorded scan holds has the number the content
    /// would take if the scan completed now. Asking changes nothing in the
    /// history (REQ-VH-vm-variables-007).
    pub fn current(&self, variable: &Variable, vm: &impl VariableView) -> CurrentValue {
        let index = variable.var_index();
        let number = match self.columns.get(&index) {
            Some(Column::Slot(_)) => vm
                .read_variable_raw(index)
                .ok()
                .and_then(|slot| ChartNumber::of_slot(variable, Slot::from_u64(slot))),
            Some(Column::Content(position)) => self
                .strings
                .get(*position)
                .map(|string| ChartNumber::of_content(string.number(vm.data_region()))),
            None => None,
        };
        CurrentValue {
            number,
            text: self.variables.render(variable, vm).text,
        }
    }

    /// The number and the text of the value `row` holds for `variable`, or
    /// `None` for a variable the history does not cover.
    fn value(&self, variable: &Variable, row: &Row) -> Option<(Option<ChartNumber>, String)> {
        let index = variable.var_index();
        match *self.columns.get(&index)? {
            Column::Slot(position) => {
                let slot = *row.slots.get(position)?;
                Some((
                    ChartNumber::of_slot(variable, slot),
                    self.variables.render_slot(index, slot).text,
                ))
            }
            Column::Content(position) => {
                let number = *row.contents.get(position)?;
                Some((
                    Some(ChartNumber::of_content(number)),
                    self.strings.get(position)?.text(number)?,
                ))
            }
        }
    }

    /// The bytes the contents of all strings take.
    fn content_bytes(&self) -> usize {
        self.strings.iter().map(StringContents::size).sum()
    }

    /// The position of the oldest recorded scan after `after`. When there is
    /// none, the number of recorded scans.
    fn first_after(&self, after: Option<ScanNumber>) -> usize {
        after.map_or(0, |after| {
            self.rows.partition_point(|row| row.recorded.scan <= after)
        })
    }
}
