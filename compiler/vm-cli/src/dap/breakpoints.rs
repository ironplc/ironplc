//! The session's breakpoints, tracked by the source file they were set in.
//!
//! The VM's [`BreakpointTable`] knows bytecode locations and nothing about
//! source files. DAP does not: a `setBreakpoints` request carries the complete
//! set for *one* source, and a client sends one request per file that has
//! breakpoints -- VS Code does so for every such file in the workspace,
//! including files the program was not built from. Replacing the whole table
//! on each request would leave only the last file's breakpoints armed, so
//! [`SourceBreakpoints`] remembers which entries belong to which source.

use std::collections::HashMap;

use ironplc_container::FunctionId;
use ironplc_vm::{BreakpointId, BreakpointTable};

/// A [`BreakpointTable`] whose entries are replaced one source at a time.
#[derive(Default)]
pub struct SourceBreakpoints {
    table: BreakpointTable,
    /// The armed breakpoints of each source, keyed by the path the client
    /// names it with.
    by_source: HashMap<String, Vec<BreakpointId>>,
}

impl SourceBreakpoints {
    /// The table to run the program against.
    pub fn table(&self) -> &BreakpointTable {
        &self.table
    }

    /// Arms `locations` as the complete set of breakpoints for `source`,
    /// removing the ones set for it before. Breakpoints of other sources are
    /// left as they are.
    pub fn replace(&mut self, source: &str, locations: &[(FunctionId, usize)]) {
        for id in self.by_source.remove(source).unwrap_or_default() {
            self.table.remove(id);
        }
        let ids = locations
            .iter()
            .map(|(function_id, offset)| self.table.add(*function_id, *offset))
            .collect();
        self.by_source.insert(source.to_string(), ids);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_when_other_source_replaced_then_keeps_this_sources_breakpoints() {
        let mut breakpoints = SourceBreakpoints::default();
        breakpoints.replace("a.st", &[(FunctionId::SCAN, 3)]);

        breakpoints.replace("b.st", &[(FunctionId::SCAN, 6)]);
        breakpoints.replace("b.st", &[]);

        assert_eq!(breakpoints.table().len(), 1);
        assert!(breakpoints.table().lookup(FunctionId::SCAN, 3).is_some());
    }

    #[test]
    fn replace_when_same_source_then_removes_its_previous_breakpoints() {
        let mut breakpoints = SourceBreakpoints::default();
        breakpoints.replace("a.st", &[(FunctionId::SCAN, 3), (FunctionId::SCAN, 6)]);

        breakpoints.replace("a.st", &[(FunctionId::SCAN, 9)]);

        assert_eq!(breakpoints.table().len(), 1);
        assert!(breakpoints.table().lookup(FunctionId::SCAN, 9).is_some());
    }

    #[test]
    fn replace_when_two_sources_share_a_location_then_removing_one_keeps_the_other() {
        let mut breakpoints = SourceBreakpoints::default();
        breakpoints.replace("a.st", &[(FunctionId::SCAN, 3)]);
        breakpoints.replace("b.st", &[(FunctionId::SCAN, 3)]);

        breakpoints.replace("a.st", &[]);

        assert!(breakpoints.table().lookup(FunctionId::SCAN, 3).is_some());
    }
}
