//! Finding and listing variables.

use std::collections::{HashMap, HashSet};

use ironplc_container::debug_format::{RenderedValue, VariableRenderer, VALUE_UNAVAILABLE};
use ironplc_container::debug_section::{read_only_reason, var_section, DebugSection, VarNameEntry};
use ironplc_container::{Container, FunctionId, ProgramInstanceEntry, Slot, VarIndex};
use ironplc_vm::VariableView;

use crate::error::{AccessError, ReadOnlyReason};
use crate::variable::Variable;

/// The program variables and globals of a container, by name.
///
/// Built once from the container's debug section; each [`find`](Self::find)
/// returns an owned [`Variable`] handle, and [`iter`](Self::iter) lists them
/// all. [`find_in`](Self::find_in) and [`iter_in`](Self::iter_in) do the same
/// for the program variables of one program instance, and
/// [`iter_function`](Self::iter_function) lists those of a function or
/// function block.
#[derive(Clone, Debug)]
pub struct Variables {
    variables: Vec<Variable>,
    /// The program variables of each program instance, by the instance's
    /// position in the task table.
    instances: Vec<Vec<Variable>>,
    /// The variables of each function, method and function block.
    functions: HashMap<FunctionId, Vec<Variable>>,
    renderer: VariableRenderer,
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
        let handle = |entry: &VarNameEntry| {
            Variable::new(
                entry,
                strings.get(&entry.var_index.raw()).copied(),
                enumerations.get(entry.type_name.as_str()).copied(),
                read_only(debug, entry.var_index.raw()),
            )
        };
        let variables = first_of_each_name(debug.program_variables())
            .map(handle)
            .collect();
        let instances = container
            .task_table
            .programs
            .iter()
            .map(|instance| {
                // A global's slot can be in an instance's range: a container
                // with one program instance gives it every slot, globals
                // included (REQ-VA-vm-variables-062).
                let own = debug.program_variables().filter(|entry| {
                    entry.var_section != var_section::VAR_GLOBAL && holds(instance, entry.var_index)
                });
                first_of_each_name(own).map(handle).collect()
            })
            .collect();
        let mut functions: HashMap<FunctionId, Vec<Variable>> = HashMap::new();
        for entry in &debug.var_names {
            if entry.function_id != FunctionId::GLOBAL_SCOPE {
                functions
                    .entry(entry.function_id)
                    .or_default()
                    .push(handle(entry));
            }
        }
        Ok(Variables {
            variables,
            instances,
            functions,
            renderer: VariableRenderer::from_debug_section(Some(debug)),
        })
    }

    /// The program variable or global called `name`, matched without regard
    /// to case as IEC identifiers are (REQ-VA-vm-variables-002), or
    /// [`AccessError::NotFound`] (REQ-VA-vm-variables-003). The variables of
    /// functions and function blocks are not among them.
    pub fn find(&self, name: &str) -> Result<Variable, AccessError> {
        find_named(&self.variables, name)
    }

    /// Every variable [`find`](Self::find) can return, once each
    /// (REQ-VA-vm-variables-006), in the order the container's debug section
    /// records them, which is the same each time for the same container
    /// (REQ-VA-vm-variables-007).
    pub fn iter(&self) -> impl Iterator<Item = &Variable> {
        self.variables.iter()
    }

    /// The program variable called `name` of the program instance at
    /// position `instance` in the container's task table, counting from 0:
    /// one the debug section records for the program, whose slot is in the
    /// instance's variable range, matched without regard to case
    /// (REQ-VA-vm-variables-061).
    ///
    /// It never returns a global (REQ-VA-vm-variables-062); those are found
    /// with [`find`](Self::find). For an instance the task table does not
    /// have, or a name none of the instance's program variables has, it
    /// returns [`AccessError::NotFound`] (REQ-VA-vm-variables-063).
    pub fn find_in(&self, instance: usize, name: &str) -> Result<Variable, AccessError> {
        find_named(self.of_instance(instance), name)
    }

    /// Every variable [`find_in`](Self::find_in) can return for the program
    /// instance at position `instance`, once each (REQ-VA-vm-variables-064),
    /// in the order the container's debug section records them
    /// (REQ-VA-vm-variables-065). Nothing for an instance the task table does
    /// not have (REQ-VA-vm-variables-066).
    pub fn iter_in(&self, instance: usize) -> impl Iterator<Item = &Variable> {
        self.of_instance(instance).iter()
    }

    /// The variables the function, method or function block `function` declares,
    /// in the order the container's debug section records them
    /// (REQ-VA-vm-variables-070). Nothing for a function it records none for
    /// (REQ-VA-vm-variables-071).
    ///
    /// The program's variables are not a function's; those are listed with
    /// [`iter_in`](Self::iter_in). A function's or function block's variables
    /// hold the values of its latest call, so they mean something only while
    /// it has a frame on the call stack.
    pub fn iter_function(&self, function: FunctionId) -> impl Iterator<Item = &Variable> {
        self.functions.get(&function).into_iter().flatten()
    }

    /// The value of `variable`, one of these variables, as display text
    /// (REQ-VA-vm-variables-072). A variable `vm` has no slot for is
    /// unavailable (REQ-VA-vm-variables-073).
    ///
    /// It covers every type, the ones [`Variable::read`] does not support
    /// among them, and reads a VM in any state.
    pub fn render(&self, variable: &Variable, vm: &impl VariableView) -> RenderedValue {
        let index = variable.var_index();
        match vm.read_variable_raw(index) {
            Ok(raw) => self.renderer.render(index.raw(), raw, vm.data_region()),
            Err(_) => RenderedValue {
                text: VALUE_UNAVAILABLE.to_string(),
                valid: false,
            },
        }
    }

    /// The text of the value `slot` holds for the variable at `index`, one of
    /// these variables, whose whole value is in its slot.
    pub(crate) fn render_slot(&self, index: VarIndex, slot: Slot) -> RenderedValue {
        self.renderer.render(index.raw(), slot.as_u64(), &[])
    }

    /// The program variables of the program instance at position `instance`,
    /// or none for an instance the task table does not have.
    fn of_instance(&self, instance: usize) -> &[Variable] {
        self.instances.get(instance).map_or(&[], Vec::as_slice)
    }
}

impl<'a> IntoIterator for &'a Variables {
    type Item = &'a Variable;
    type IntoIter = std::slice::Iter<'a, Variable>;

    fn into_iter(self) -> Self::IntoIter {
        self.variables.iter()
    }
}

/// The first of `variables` called `name`, matched without regard to case,
/// or [`AccessError::NotFound`].
fn find_named(variables: &[Variable], name: &str) -> Result<Variable, AccessError> {
    variables
        .iter()
        .find(|variable| variable.name().eq_ignore_ascii_case(name))
        .cloned()
        .ok_or_else(|| AccessError::NotFound {
            name: name.to_string(),
        })
}

/// `entries` without each entry whose name, without regard to case, an
/// earlier one already has.
///
/// A lookup matches without regard to case and returns the first match, so a
/// later name equal to an earlier one is one it never returns, and is not
/// listed (REQ-VA-vm-variables-006, REQ-VA-vm-variables-064).
fn first_of_each_name<'a>(
    entries: impl Iterator<Item = &'a VarNameEntry>,
) -> impl Iterator<Item = &'a VarNameEntry> {
    let mut names = HashSet::new();
    entries.filter(move |entry| names.insert(entry.name.to_ascii_lowercase()))
}

/// Whether the slot `var_index` is in `instance`'s variable range, the
/// `var_table_count` slots from `var_table_offset`.
///
/// Tested by the slot's distance from the offset, as the VM tests access, so
/// a range ending at the last slot does not overflow `u16`.
fn holds(instance: &ProgramInstanceEntry, var_index: VarIndex) -> bool {
    var_index
        .raw()
        .checked_sub(instance.var_table_offset)
        .is_some_and(|distance| distance < instance.var_table_count)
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
