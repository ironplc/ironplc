//! Finding a variable by name.

use std::collections::{HashMap, HashSet};

use ironplc_container::debug_section::{read_only_reason, DebugSection};
use ironplc_container::Container;

use crate::error::{AccessError, ReadOnlyReason};
use crate::variable::Variable;

/// The program variables and globals of a container, by name.
///
/// Built once from the container's debug section; each [`find`](Self::find)
/// returns an owned [`Variable`] handle, and [`iter`](Self::iter) lists them
/// all.
#[derive(Clone, Debug)]
pub struct Variables {
    variables: Vec<Variable>,
}

impl Variables {
    /// Builds the lookup from `container`'s debug section, or returns
    /// [`AccessError::NoDebugSection`] for a container without one
    /// (REQ-VA-vm-variables-001).
    pub fn new(container: &Container) -> Result<Variables, AccessError> {
        let debug = container
            .debug_section
            .as_ref()
            .ok_or(AccessError::NoDebugSection)?;
        let strings: HashMap<u16, _> = debug
            .string_layouts
            .iter()
            .map(|layout| (layout.var_index.raw(), layout))
            .collect();
        let enumerations: HashMap<&str, _> = debug
            .enum_defs
            .iter()
            .map(|def| (def.type_name.as_str(), def))
            .collect();
        let mut names = HashSet::new();
        let mut variables = Vec::new();
        for entry in debug.program_variables() {
            // `find` matches without regard to case and returns the first
            // match, so a later name equal to an earlier one is one `find`
            // never returns, and is not listed (REQ-VA-vm-variables-006).
            if !names.insert(entry.name.to_ascii_lowercase()) {
                continue;
            }
            variables.push(Variable::new(
                entry,
                strings.get(&entry.var_index.raw()).copied(),
                enumerations.get(entry.type_name.as_str()).copied(),
                read_only(debug, entry.var_index.raw()),
            ));
        }
        Ok(Variables { variables })
    }

    /// The program variable or global called `name`, matched without regard
    /// to case as IEC identifiers are (REQ-VA-vm-variables-002), or
    /// [`AccessError::NotFound`] (REQ-VA-vm-variables-003). The variables of
    /// functions and function blocks are not among them.
    pub fn find(&self, name: &str) -> Result<Variable, AccessError> {
        self.variables
            .iter()
            .find(|variable| variable.name().eq_ignore_ascii_case(name))
            .cloned()
            .ok_or_else(|| AccessError::NotFound {
                name: name.to_string(),
            })
    }

    /// Every variable [`find`](Self::find) can return, once each
    /// (REQ-VA-vm-variables-006), in the order the container's debug section
    /// records them, which is the same each time for the same container
    /// (REQ-VA-vm-variables-007).
    pub fn iter(&self) -> impl Iterator<Item = &Variable> {
        self.variables.iter()
    }
}

impl<'a> IntoIterator for &'a Variables {
    type Item = &'a Variable;
    type IntoIter = std::slice::Iter<'a, Variable>;

    fn into_iter(self) -> Self::IntoIter {
        self.variables.iter()
    }
}

/// Why nothing outside the program may write the variable in slot
/// `var_index`, or `None` when it can be written.
///
/// A debug section without the read-only table makes every variable read-only
/// (REQ-VA-vm-variables-053), and so does a reason this version does not
/// know (REQ-VA-container-015).
fn read_only(debug: &DebugSection, var_index: u16) -> Option<ReadOnlyReason> {
    let Some(entries) = &debug.read_only_vars else {
        return Some(ReadOnlyReason::NotRecorded);
    };
    let entry = entries
        .iter()
        .find(|entry| entry.var_index.raw() == var_index)?;
    Some(match entry.reason {
        read_only_reason::CONSTANT => ReadOnlyReason::Constant,
        read_only_reason::MAINTAINED_BY_VM => ReadOnlyReason::MaintainedByVm,
        _ => ReadOnlyReason::NotRecorded,
    })
}
