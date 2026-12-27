//! The recent history of a program's variables.
//!
//! A [`History`] records what every variable holds at the end of each scan,
//! and answers what changed over the last ones, as text and as numbers to
//! draw. Recording copies storage and decodes nothing, so a scan never pays
//! for values nobody looks at; reading decodes, for the variables asked for.
//!
//! See `specs/design/variable-history.md` §2 (`REQ-VH-vm-variables-*`).

mod contents;
mod number;
mod ring;

use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroUsize;
use std::time::Duration;

use ironplc_container::debug_format::{
    string_literal, VariableRenderer, VALUE_INVALID, VALUE_UNAVAILABLE,
};
use ironplc_container::{Container, Slot, VarIndex};
use ironplc_vm::VariableView;

use self::contents::Contents;
use self::number::number;
use self::ring::Ring;
use crate::error::AccessError;
use crate::variable::Variable;
use crate::variables::Variables;

/// The most bytes the recorded slots and string numbers take
/// (REQ-VH-vm-variables-021).
const MAX_CELL_BYTES: usize = 16 * 1024 * 1024;

/// The most bytes the recorded string contents take
/// (REQ-VH-vm-variables-022).
const MAX_CONTENT_BYTES: usize = 16 * 1024 * 1024;

/// A scan a [`History`] holds the values of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordedScan {
    /// The number of the scan, as the program counts them.
    pub scan: u64,
    /// The program time the scan ran at.
    pub program_time: Duration,
}

/// What a variable held at the end of a recorded scan.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    /// The first recorded scan at whose end the variable held the value.
    pub scan: u64,
    /// The number to draw the value at, or `None` for a value that has none.
    pub number: Option<f64>,
    /// The text of the value.
    pub text: String,
}

/// What a variable holds now.
#[derive(Clone, Debug, PartialEq)]
pub struct CurrentValue {
    /// The number to draw the value at, or `None` for a value that has none.
    pub number: Option<f64>,
    /// The text of the value.
    pub text: String,
}

/// The values the variables of a program had at the end of its last scans.
///
/// It covers the variables [`Variables::iter`] lists, whose handles it is
/// asked with (REQ-VH-vm-variables-001). It belongs to one run of one
/// container: a program that starts over needs a new one.
pub struct History {
    renderer: VariableRenderer,
    /// The variables with a type that can be read, which are the ones that
    /// have a history (REQ-VH-vm-variables-017). A variable's position is its
    /// column.
    variables: Vec<Variable>,
    /// The slot of the variable in each column, side by side because every
    /// scan copies them all.
    slots: Vec<VarIndex>,
    /// The column of the variable in each slot.
    columns: HashMap<VarIndex, usize>,
    /// The contents each string variable had, by its column.
    strings: BTreeMap<usize, Contents>,
    /// For each scan the value of the variable in each column: its slot, or
    /// what stands for the content of a string.
    ring: Ring,
    /// The bytes the contents of all strings take.
    content_bytes: usize,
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
        let variables: Vec<Variable> = Variables::new(container)?
            .iter()
            .filter(|variable| variable.value_type().is_some())
            .cloned()
            .collect();
        let slots: Vec<VarIndex> = variables.iter().map(Variable::var_index).collect();
        Ok(History {
            renderer: VariableRenderer::new(container),
            columns: slots.iter().copied().zip(0..).collect(),
            strings: (0..)
                .zip(&variables)
                .filter(|(_, variable)| variable.char_width().is_some())
                .map(|(column, _)| (column, Contents::default()))
                .collect(),
            ring: Ring::new(variables.len(), scans, MAX_CELL_BYTES),
            variables,
            slots,
            content_bytes: 0,
        })
    }

    /// The most scans it keeps: as many as it was created for, or as many of
    /// them as fit in 16 MiB (REQ-VH-vm-variables-020,
    /// REQ-VH-vm-variables-021).
    ///
    /// It can hold fewer when the program's strings change a lot, because
    /// their contents take at most another 16 MiB (REQ-VH-vm-variables-022).
    pub fn capacity(&self) -> NonZeroUsize {
        self.ring.capacity()
    }

    /// Records the values `vm` holds as those at the end of `scan`, which ran
    /// at `program_time`.
    ///
    /// `vm` runs the container the history was created for, and `scan` is
    /// later than any recorded before. One that is not is left out, so what a
    /// history holds is always in order. Recording never fails and changes
    /// nothing in the VM (REQ-VH-vm-variables-005).
    pub fn record(&mut self, vm: &impl VariableView, scan: u64, program_time: Duration) {
        let newest = self.ring.scans().back();
        if newest.is_some_and(|newest| newest.scan >= scan) {
            return;
        }
        // The strings come before the oldest scans go, so a content that only
        // those hold keeps its number, the one `current` gave for it
        // (REQ-VH-vm-variables-019).
        for (column, contents) in &mut self.strings {
            let content = self.variables[*column].string_content(vm.data_region());
            self.content_bytes += contents.record(content);
        }
        while self.ring.is_full() || self.content_bytes > MAX_CONTENT_BYTES {
            if !self.drop_oldest() {
                break;
            }
        }
        let row = self.ring.push(RecordedScan { scan, program_time });
        for (cell, slot) in row.iter_mut().zip(&self.slots) {
            // A VM that runs the container has a slot for each variable the
            // container names.
            *cell = vm.read_variable_raw(*slot).unwrap_or_default();
        }
        for (column, contents) in &self.strings {
            row[*column] = contents.newest();
        }
    }

    /// The recorded scans after `after`, or all of them for `None`, oldest
    /// first (REQ-VH-vm-variables-006).
    pub fn scans(&self, after: Option<u64>) -> impl Iterator<Item = RecordedScan> + '_ {
        self.ring
            .scans()
            .iter()
            .skip(self.first_after(after))
            .copied()
    }

    /// What changed after scan `after`, or in every recorded scan for `None`:
    /// a [`Point`] for the oldest recorded scan, and one for each at whose end
    /// `variable` held another value than at the end of the recorded scan
    /// before it (REQ-VH-vm-variables-002).
    ///
    /// With `after`, only the points of later scans
    /// (REQ-VH-vm-variables-004). Nothing for a variable the history does not
    /// cover, or whose type cannot be read (REQ-VH-vm-variables-017).
    pub fn changes(&self, variable: &Variable, after: Option<u64>) -> Changes<'_> {
        let position = self.first_after(after);
        let column = self.columns.get(&variable.var_index()).copied();
        let before = column.and_then(|column| {
            let (_, cell) = self.ring.cell(position.checked_sub(1)?, column)?;
            Some((cell, self.recorded_value(column, cell)?))
        });
        Changes {
            history: self,
            column,
            position,
            before,
        }
    }

    /// The text and the number of the value `vm` holds for `variable` now,
    /// whether or not a scan has recorded it.
    ///
    /// A string whose content no recorded scan holds has the number the
    /// content would take if the scan completed now
    /// (REQ-VH-vm-variables-007).
    pub fn current(&self, variable: &Variable, vm: &impl VariableView) -> CurrentValue {
        let index = variable.var_index();
        let Ok(slot) = vm.read_variable_raw(index) else {
            return CurrentValue {
                number: None,
                text: VALUE_UNAVAILABLE.to_string(),
            };
        };
        let contents = self
            .columns
            .get(&index)
            .and_then(|column| self.strings.get(column));
        CurrentValue {
            number: match contents {
                Some(contents) => variable
                    .string_content(vm.data_region())
                    .map(|content| contents.number(content) as f64),
                None => slot_number(variable, slot),
            },
            text: self
                .renderer
                .render(index.raw(), slot, vm.data_region())
                .text,
        }
    }

    /// The position of the oldest recorded scan after `after`, counting from
    /// the oldest. When there is none, the number of recorded scans.
    fn first_after(&self, after: Option<u64>) -> usize {
        after.map_or(0, |after| {
            self.ring
                .scans()
                .partition_point(|recorded| recorded.scan <= after)
        })
    }

    /// Drops the oldest recorded scan and the contents only it held. `false`
    /// when no scan is recorded.
    fn drop_oldest(&mut self) -> bool {
        let Some(cells) = self.ring.oldest() else {
            return false;
        };
        for (column, contents) in &mut self.strings {
            self.content_bytes -= contents.release(cells[*column]);
        }
        self.ring.drop_oldest();
        true
    }

    /// The value that `cell` holds for the variable in `column`.
    fn recorded_value(&self, column: usize, cell: u64) -> Option<CurrentValue> {
        let variable = self.variables.get(column)?;
        let contents = self.strings.get(&column);
        let Some((contents, char_width)) = contents.zip(variable.char_width()) else {
            return Some(CurrentValue {
                number: slot_number(variable, cell),
                // The value is in the slot, so the text needs no data region.
                text: self
                    .renderer
                    .render(variable.var_index().raw(), cell, &[])
                    .text,
            });
        };
        let content = contents.content(cell);
        Some(CurrentValue {
            number: content.map(|_| cell as f64),
            text: content.map_or_else(
                || VALUE_INVALID.to_string(),
                |content| string_literal(char_width, content),
            ),
        })
    }
}

/// The number of the value `slot` holds for `variable`, which is not a string.
fn slot_number(variable: &Variable, slot: u64) -> Option<f64> {
    let value = variable.decode_slot(Slot::from_u64(slot)).ok()?;
    number(variable, &value)
}

/// The points [`History::changes`] yields, oldest first.
pub struct Changes<'a> {
    history: &'a History,
    /// The variable's column in the history.
    column: Option<usize>,
    /// The position of the next recorded scan to look at.
    position: usize,
    /// What the recorded scan before that one holds, as recorded and as
    /// decoded, or `None` when there is none.
    before: Option<(u64, CurrentValue)>,
}

impl Iterator for Changes<'_> {
    type Item = Point;

    fn next(&mut self) -> Option<Point> {
        let column = self.column?;
        loop {
            let (recorded, cell) = self.history.ring.cell(self.position, column)?;
            self.position += 1;
            if matches!(&self.before, Some((before, _)) if *before == cell) {
                continue;
            }
            let value = self.history.recorded_value(column, cell)?;
            // Slots that differ can hold the same value, as when they differ
            // in bits the declared type does not have.
            let changed = !matches!(&self.before, Some((_, before)) if *before == value);
            self.before = Some((cell, value.clone()));
            if changed {
                return Some(Point {
                    scan: recorded.scan,
                    number: value.number,
                    text: value.text,
                });
            }
        }
    }
}
