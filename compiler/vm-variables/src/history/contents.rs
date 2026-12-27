//! The contents a string variable had in the recorded scans.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Stands in a recorded scan for a string that could not be read. It is no
/// content's number.
const UNREADABLE: u64 = u64::MAX;

/// Each distinct content that a recorded scan holds for one string variable,
/// stored once, with the number that stands for it
/// (`specs/design/variable-history.md` §2.1).
#[derive(Default)]
pub(super) struct Contents {
    /// In the order of their numbers, which is the order they were first seen.
    held: VecDeque<Held>,
    /// The numbers of the contents in `held`, which share their bytes.
    numbers: HashMap<Arc<[u8]>, u64>,
    /// What stands for the content of the newest scan, once one is recorded.
    newest: Option<u64>,
    /// The number the next new content takes.
    next: u64,
}

/// A content, its number, and how many recorded scans hold it.
struct Held {
    number: u64,
    content: Arc<[u8]>,
    scans: usize,
}

impl Contents {
    /// The number of `content`, or for one that no recorded scan holds the
    /// number it would take.
    pub(super) fn number(&self, content: &[u8]) -> u64 {
        self.numbers.get(content).copied().unwrap_or(self.next)
    }

    /// The content `number` stands for, or `None` when no recorded scan holds
    /// it or the string could not be read.
    pub(super) fn content(&self, number: u64) -> Option<&[u8]> {
        self.position(number)
            .map(|position| &*self.held[position].content)
    }

    /// What stands for the content of the newest scan.
    pub(super) fn newest(&self) -> u64 {
        self.newest.unwrap_or(UNREADABLE)
    }

    /// Records `content` as that of one more scan, now the newest, or that the
    /// string could not be read for `None`. Returns by how many bytes the
    /// stored contents grew.
    pub(super) fn record(&mut self, content: Option<&[u8]>) -> usize {
        let Some(content) = content else {
            self.newest = Some(UNREADABLE);
            return 0;
        };
        // Most scans leave a string as it was, which one comparison tells.
        let number = match self.newest {
            Some(newest) if self.content(newest) == Some(content) => newest,
            _ => self.number(content),
        };
        self.newest = Some(number);
        if let Some(position) = self.position(number) {
            self.held[position].scans += 1;
            return 0;
        }
        let stored: Arc<[u8]> = content.into();
        self.numbers.insert(Arc::clone(&stored), number);
        self.held.push_back(Held {
            number,
            content: stored,
            scans: 1,
        });
        self.next += 1;
        content.len()
    }

    /// Drops one of the scans that hold `number`, and with the last of them
    /// the content. Returns by how many bytes the stored contents shrank.
    pub(super) fn release(&mut self, number: u64) -> usize {
        let Some(position) = self.position(number) else {
            return 0;
        };
        self.held[position].scans -= 1;
        if self.held[position].scans > 0 {
            return 0;
        }
        self.held.remove(position).map_or(0, |forgotten| {
            self.numbers.remove(&forgotten.content);
            forgotten.content.len()
        })
    }

    /// The position in `held` of the content `number` stands for.
    fn position(&self, number: u64) -> Option<usize> {
        self.held
            .binary_search_by_key(&number, |held| held.number)
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records `content` and returns its number and the growth in bytes.
    fn record(contents: &mut Contents, content: &str) -> (u64, usize) {
        let grown = contents.record(Some(content.as_bytes()));
        (contents.newest(), grown)
    }

    #[test]
    fn record_when_new_contents_then_numbers_in_order_seen() {
        let mut contents = Contents::default();
        assert_eq!(record(&mut contents, "one"), (0, 3));
        assert_eq!(record(&mut contents, "three"), (1, 5));
        assert_eq!(record(&mut contents, ""), (2, 0));
        assert_eq!(contents.content(1), Some(b"three".as_slice()));
        assert_eq!(contents.content(2), Some(b"".as_slice()));
    }

    #[test]
    fn record_when_content_held_then_same_number_and_no_growth() {
        let mut contents = Contents::default();
        record(&mut contents, "one");
        assert_eq!(record(&mut contents, "one"), (0, 0));
        record(&mut contents, "two");
        assert_eq!(record(&mut contents, "one"), (0, 0));
    }

    #[test]
    fn release_when_other_scans_hold_content_then_kept() {
        let mut contents = Contents::default();
        record(&mut contents, "one");
        record(&mut contents, "one");
        assert_eq!(contents.release(0), 0);
        assert_eq!(contents.content(0), Some(b"one".as_slice()));
        assert_eq!(contents.release(0), 3);
        assert_eq!(contents.content(0), None);
    }

    #[test]
    fn record_when_content_was_forgotten_then_next_number() {
        let mut contents = Contents::default();
        record(&mut contents, "one");
        record(&mut contents, "two");
        contents.release(0);
        assert_eq!(contents.number(b"one"), 2);
        assert_eq!(record(&mut contents, "one"), (2, 3));
    }

    #[test]
    fn record_when_unreadable_then_no_content_and_no_number_used() {
        let mut contents = Contents::default();
        assert_eq!(contents.record(None), 0);
        let unreadable = contents.newest();
        assert_eq!(contents.content(unreadable), None);
        assert_eq!(contents.release(unreadable), 0);
        assert_eq!(record(&mut contents, "one"), (0, 3));
    }
}
