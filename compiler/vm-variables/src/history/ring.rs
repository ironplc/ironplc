//! The last scans, each with one cell for every recorded variable.

use std::collections::VecDeque;
use std::num::NonZeroUsize;
use std::ops::Range;

use super::RecordedScan;

/// The size of a cell in bytes.
const CELL_BYTES: usize = size_of::<u64>();

/// A table with a row for each recorded scan and a column for each recorded
/// variable, whose oldest row makes room for the newest.
///
/// The cells are allocated once, when the ring is created.
pub(super) struct Ring {
    /// `capacity` rows of `width` cells.
    cells: Vec<u64>,
    width: usize,
    capacity: NonZeroUsize,
    /// The row of `cells` that holds the oldest scan.
    first_row: usize,
    /// The recorded scans, oldest first. The one at position `i` is in row
    /// `first_row + i`, counting on from the first row after the last.
    scans: VecDeque<RecordedScan>,
}

impl Ring {
    /// A ring of `width` columns that keeps the last `scans` scans, or as many
    /// as `max_bytes` holds the cells of if that is fewer. It always keeps at
    /// least one.
    pub(super) fn new(width: usize, scans: NonZeroUsize, max_bytes: usize) -> Ring {
        // A ring without columns is limited as if it had one, so that it too
        // keeps a bounded number of scans.
        let row_bytes = width.max(1).saturating_mul(CELL_BYTES);
        let capacity = NonZeroUsize::new(max_bytes / row_bytes)
            .unwrap_or(NonZeroUsize::MIN)
            .min(scans);
        Ring {
            cells: vec![0; width * capacity.get()],
            width,
            capacity,
            first_row: 0,
            scans: VecDeque::new(),
        }
    }

    /// The most scans the ring keeps.
    pub(super) fn capacity(&self) -> NonZeroUsize {
        self.capacity
    }

    /// The recorded scans, oldest first.
    pub(super) fn scans(&self) -> &VecDeque<RecordedScan> {
        &self.scans
    }

    /// Whether recording another scan drops the oldest.
    pub(super) fn is_full(&self) -> bool {
        self.scans.len() == self.capacity.get()
    }

    /// Records `scan` as the newest and returns its cells, for the caller to
    /// fill. A full ring drops the oldest scan for it.
    pub(super) fn push(&mut self, scan: RecordedScan) -> &mut [u64] {
        if self.is_full() {
            self.drop_oldest();
        }
        let row = self.row(self.scans.len());
        self.scans.push_back(scan);
        &mut self.cells[row]
    }

    /// The cells of the oldest scan, or `None` when no scan is recorded.
    pub(super) fn oldest(&self) -> Option<&[u64]> {
        (!self.scans.is_empty()).then(|| &self.cells[self.row(0)])
    }

    /// Drops the oldest scan, if any is recorded.
    pub(super) fn drop_oldest(&mut self) {
        if self.scans.pop_front().is_some() {
            self.first_row = (self.first_row + 1) % self.capacity;
        }
    }

    /// The scan at `position`, counting from the oldest, and its cell in
    /// `column`, or `None` when there are not that many scans or columns.
    pub(super) fn cell(&self, position: usize, column: usize) -> Option<(RecordedScan, u64)> {
        let scan = self.scans.get(position)?;
        let cell = self.cells[self.row(position)].get(column)?;
        Some((*scan, *cell))
    }

    /// The range of `cells` that the scan at `position` has.
    fn row(&self, position: usize) -> Range<usize> {
        let start = (self.first_row + position) % self.capacity * self.width;
        start..start + self.width
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn scans(count: usize) -> NonZeroUsize {
        NonZeroUsize::new(count).unwrap()
    }

    fn scan(number: u64) -> RecordedScan {
        RecordedScan {
            scan: number,
            program_time: Duration::from_millis(number),
        }
    }

    /// Records the scans `numbers` in `ring`, each cell holding its scan's
    /// number times ten, plus its column.
    fn fill(ring: &mut Ring, numbers: Range<u64>) {
        for number in numbers {
            for (cell, column) in ring.push(scan(number)).iter_mut().zip(0..) {
                *cell = number * 10 + column;
            }
        }
    }

    /// The cells of `column`, oldest scan first.
    fn column(ring: &Ring, column: usize) -> Vec<u64> {
        (0..)
            .map_while(|position| ring.cell(position, column))
            .map(|(_, cell)| cell)
            .collect()
    }

    #[test]
    fn push_when_not_full_then_keeps_every_scan() {
        let mut ring = Ring::new(2, scans(3), usize::MAX);
        fill(&mut ring, 1..3);
        assert_eq!(column(&ring, 0), [10, 20]);
        assert_eq!(column(&ring, 1), [11, 21]);
        assert!(!ring.is_full());
    }

    #[test]
    fn push_when_full_then_drops_oldest() {
        let mut ring = Ring::new(2, scans(3), usize::MAX);
        fill(&mut ring, 1..9);
        assert_eq!(column(&ring, 0), [60, 70, 80]);
        assert_eq!(column(&ring, 1), [61, 71, 81]);
        assert_eq!(ring.oldest(), Some([60, 61].as_slice()));
        assert_eq!(ring.scans(), &[scan(6), scan(7), scan(8)]);
    }

    #[test]
    fn drop_oldest_when_scans_recorded_then_later_scans_stay_in_order() {
        let mut ring = Ring::new(1, scans(3), usize::MAX);
        fill(&mut ring, 1..5);
        ring.drop_oldest();
        ring.drop_oldest();
        assert_eq!(column(&ring, 0), [40]);
        fill(&mut ring, 5..7);
        assert_eq!(column(&ring, 0), [40, 50, 60]);
    }

    #[test]
    fn drop_oldest_when_empty_then_nothing() {
        let mut ring = Ring::new(1, scans(2), usize::MAX);
        ring.drop_oldest();
        assert_eq!(ring.oldest(), None);
        fill(&mut ring, 1..3);
        assert_eq!(column(&ring, 0), [10, 20]);
    }

    #[test]
    fn new_when_scans_do_not_fit_then_capacity_is_what_does() {
        assert_eq!(Ring::new(2, scans(10), 160).capacity(), scans(10));
        assert_eq!(Ring::new(2, scans(10), 159).capacity(), scans(9));
        assert_eq!(Ring::new(2, scans(10), 0).capacity(), scans(1));
    }

    #[test]
    fn new_when_no_columns_then_capacity_is_bounded() {
        assert_eq!(Ring::new(0, scans(3), 1024).capacity(), scans(3));
        assert_eq!(Ring::new(0, NonZeroUsize::MAX, 1024).capacity(), scans(128));
    }

    #[test]
    fn cell_when_no_such_scan_or_column_then_none() {
        let mut ring = Ring::new(1, scans(2), usize::MAX);
        fill(&mut ring, 1..2);
        assert_eq!(ring.cell(0, 0), Some((scan(1), 10)));
        assert_eq!(ring.cell(1, 0), None);
        assert_eq!(ring.cell(0, 1), None);
    }
}
