//! The contents a string variable had in the recorded scans
//! (`specs/design/variable-history.md` §2.1).

use ironplc_container::debug_format::{string_literal, VALUE_INVALID};
use ironplc_container::CharWidth;

use crate::history::ScanNumber;
use crate::variable::Variable;

/// Stands for one content of one string variable, which numbers its contents
/// from 0 in the order they are first seen (REQ-VH-vm-variables-018).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ContentNumber(u64);

impl ContentNumber {
    /// The number itself.
    pub(crate) const fn raw(self) -> u64 {
        self.0
    }
}

/// The contents that the recorded scans hold for one string variable.
pub(crate) struct StringContents {
    variable: Variable,
    char_width: CharWidth,
    /// Each content once, in the order of the numbers.
    held: Vec<Content>,
    /// The number the next new content takes.
    next: ContentNumber,
    /// The bytes the contents take.
    size: usize,
}

struct Content {
    number: ContentNumber,
    /// `None` stands for a string that could not be read, which happens only
    /// when the VM does not run the container the variable is from.
    bytes: Option<Box<[u8]>>,
    /// The last recorded scan that holds the content.
    last_scan: ScanNumber,
}

impl Content {
    fn size(&self) -> usize {
        self.bytes.as_ref().map_or(0, |bytes| bytes.len())
    }
}

impl StringContents {
    /// No contents yet for `variable`, or `None` when it is not a string.
    pub(crate) fn new(variable: &Variable) -> Option<Self> {
        Some(StringContents {
            char_width: variable.char_width()?,
            variable: variable.clone(),
            held: Vec::new(),
            next: ContentNumber(0),
            size: 0,
        })
    }

    pub(crate) fn variable(&self) -> &Variable {
        &self.variable
    }

    /// The bytes the contents take.
    pub(crate) fn size(&self) -> usize {
        self.size
    }

    /// Records the content the string has in `data_region` as that of `scan`,
    /// the newest scan, and returns its number.
    pub(crate) fn record(&mut self, data_region: &[u8], scan: ScanNumber) -> ContentNumber {
        let bytes = self.variable.string_content(data_region);
        // The newest first, because a string rarely changes.
        let mut newest_first = self.held.iter_mut().rev();
        if let Some(held) = newest_first.find(|held| held.bytes.as_deref() == bytes) {
            held.last_scan = scan;
            return held.number;
        }
        let content = Content {
            number: self.next,
            bytes: bytes.map(Box::from),
            last_scan: scan,
        };
        self.next = ContentNumber(self.next.0 + 1);
        self.size += content.size();
        let number = content.number;
        self.held.push(content);
        number
    }

    /// Forgets the contents that no scan after `scan` holds
    /// (REQ-VH-vm-variables-019).
    pub(crate) fn forget_until(&mut self, scan: ScanNumber) {
        self.held.retain(|content| content.last_scan > scan);
        self.size = self.held.iter().map(Content::size).sum();
    }

    /// The text of the content `number` stands for, or `None` when no recorded
    /// scan holds it.
    pub(crate) fn text(&self, number: ContentNumber) -> Option<String> {
        let position = self
            .held
            .binary_search_by_key(&number, |content| content.number)
            .ok()?;
        Some(match &self.held.get(position)?.bytes {
            Some(bytes) => string_literal(self.char_width, bytes),
            None => VALUE_INVALID.to_string(),
        })
    }
}
