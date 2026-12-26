//! What the Variables view shows for a selected call-stack frame.
//!
//! A frame's variables are grouped by the section that declares them, beside
//! the globals and the VM's own `Runtime` state
//! (`specs/design/debugger-support.md` §"Scopes"). Variables are listed and
//! rendered through `ironplc-vm-variables`, so this module never decodes
//! storage.

use ironplc_container::debug_format::VariableRenderer;
use ironplc_container::{Container, FunctionId, VarIndex};
use ironplc_vm::VmRunning;
use ironplc_vm_variables::{VarSection, Variable as ProgramVariable, Variables};

use super::types::{Scope, Variable};

/// The position of the program's one instance in the task table: the launch
/// preconditions refuse a container with more.
const PROGRAM_INSTANCE: usize = 0;

/// One group of a frame's variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Locals,
    Inputs,
    Outputs,
    InOut,
    Globals,
}

impl Group {
    /// Every group, in the order they are shown.
    const ALL: [Group; 5] = [
        Group::Locals,
        Group::Inputs,
        Group::Outputs,
        Group::InOut,
        Group::Globals,
    ];

    fn name(self) -> &'static str {
        match self {
            Group::Locals => "Locals",
            Group::Inputs => "Inputs",
            Group::Outputs => "Outputs",
            Group::InOut => "In/Out",
            Group::Globals => "Globals",
        }
    }

    /// The group that shows the variables declared in `section`. A section
    /// this version has no group for is shown with the locals, so that its
    /// variables do not disappear.
    fn of(section: Option<VarSection>) -> Group {
        match section {
            Some(VarSection::Input) => Group::Inputs,
            Some(VarSection::Output) => Group::Outputs,
            Some(VarSection::InOut) => Group::InOut,
            Some(VarSection::External | VarSection::Global) => Group::Globals,
            // `VAR`, `VAR_TEMP`, and a section with no group of its own.
            Some(_) | None => Group::Locals,
        }
    }
}

/// What a scope's `variablesReference` names.
///
/// The reference is computed from the frame and the group rather than
/// allocated, so nothing has to be forgotten when the program resumes. Every
/// scope's reference is below 2^20, which leaves the ones above for handles
/// allocated at a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handle {
    /// Every slot, for a container that records no variable names.
    Unnamed,
    /// The VM's own state.
    Runtime,
    /// The variables of `group` that the frame at index `frame` sees.
    Frame { frame: usize, group: Group },
}

impl Handle {
    const UNNAMED: i64 = 1;
    const RUNTIME: i64 = 2;
    /// The reference of the outermost frame's first group. The other groups
    /// follow it, then those of the next frame. The VM bounds the call depth
    /// by a `u16`, so the last is below 2^20.
    const FIRST_FRAME: i64 = 3;

    fn reference(self) -> i64 {
        match self {
            Handle::Unnamed => Self::UNNAMED,
            Handle::Runtime => Self::RUNTIME,
            Handle::Frame { frame, group } => {
                Self::FIRST_FRAME + (frame * Group::ALL.len()) as i64 + group as i64
            }
        }
    }

    /// The handle `reference` names, or `None` when no scope has it.
    fn from_reference(reference: i64) -> Option<Handle> {
        match reference {
            Self::UNNAMED => Some(Handle::Unnamed),
            Self::RUNTIME => Some(Handle::Runtime),
            _ => {
                let position = usize::try_from(reference.checked_sub(Self::FIRST_FRAME)?).ok()?;
                Some(Handle::Frame {
                    frame: position / Group::ALL.len(),
                    group: Group::ALL[position % Group::ALL.len()],
                })
            }
        }
    }

    fn scope(self, name: &str) -> Scope {
        Scope {
            name: name.to_string(),
            variables_reference: self.reference(),
            expensive: false,
        }
    }
}

/// Answers `scopes` and `variables` requests for one container.
pub struct Scopes {
    /// `None` when the container records no variable names.
    variables: Option<Variables>,
    /// The function the program's body runs as.
    program: Option<FunctionId>,
}

impl Scopes {
    pub fn new(container: &Container) -> Scopes {
        let named = container
            .debug_section
            .as_ref()
            .is_some_and(|debug| !debug.var_names.is_empty());
        Scopes {
            variables: named.then(|| Variables::new(container).ok()).flatten(),
            program: container
                .task_table
                .programs
                .get(PROGRAM_INSTANCE)
                .map(|instance| instance.entry_function_id),
        }
    }

    /// The scopes of the frame at index `frame` of the VM's frames: each
    /// group that has a variable in it, then `Runtime`.
    ///
    /// A container without variable names has nothing to group by, so all its
    /// slots are in one `Program` scope.
    pub fn of_frame(&self, running: &VmRunning, frame: usize) -> Vec<Scope> {
        let mut scopes = match &self.variables {
            None => vec![Handle::Unnamed.scope("Program")],
            Some(variables) => Group::ALL
                .into_iter()
                .filter(|group| !self.group(variables, running, frame, *group).is_empty())
                .map(|group| Handle::Frame { frame, group }.scope(group.name()))
                .collect(),
        };
        scopes.push(Handle::Runtime.scope("Runtime"));
        scopes
    }

    /// The variables of the scope `reference` names. A reference that names
    /// none yields nothing, rather than a plausible-looking wrong answer.
    pub fn variables(&self, running: &VmRunning, reference: i64) -> Vec<Variable> {
        match (Handle::from_reference(reference), &self.variables) {
            (Some(Handle::Runtime), _) => runtime_variables(running),
            (Some(Handle::Unnamed), None) => unnamed_variables(running),
            (Some(Handle::Frame { frame, group }), Some(variables)) => self
                .group(variables, running, frame, group)
                .into_iter()
                .map(|variable| Variable {
                    name: variable.name().to_string(),
                    value: variables.render(variable, running).text,
                    type_name: Some(variable.type_name().to_string()),
                    variables_reference: 0,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The variables of `group` that the frame at index `frame` sees: its
    /// POU's own, and the globals. Nothing for a frame the VM does not have.
    fn group<'a>(
        &self,
        variables: &'a Variables,
        running: &VmRunning,
        frame: usize,
        group: Group,
    ) -> Vec<&'a ProgramVariable> {
        let Some(function_id) = running.debug_frames().get(frame).map(|f| f.function_id) else {
            return Vec::new();
        };
        let globals = variables
            .iter()
            .filter(|variable| variable.section() == Some(VarSection::Global));
        let in_group = |variable: &&ProgramVariable| Group::of(variable.section()) == group;
        if self.program == Some(function_id) {
            let own = variables.iter_in(PROGRAM_INSTANCE);
            own.chain(globals).filter(in_group).collect()
        } else {
            let own = variables.iter_function(function_id);
            own.chain(globals).filter(in_group).collect()
        }
    }
}

/// Every variable slot, as `var[i]`.
fn unnamed_variables(running: &VmRunning) -> Vec<Variable> {
    let renderer = VariableRenderer::from_debug_section(None);
    (0..running.num_variables())
        .map(|index| {
            let raw = running
                .read_variable_raw(VarIndex::new(index))
                .unwrap_or_default();
            Variable {
                name: renderer.name(index),
                value: renderer.render(index, raw, running.data_region()).text,
                type_name: None,
                variables_reference: 0,
            }
        })
        .collect()
}

/// The `Runtime` scope's contents: VM-level state that is not a program
/// variable — the completed-scan-cycle count and the VM's monotonic uptime,
/// which the client re-reads at every stop, so they are simply on screen rather
/// than behind a "show me" button. Cycle timing and next-due can join this list
/// without adding another scope.
fn runtime_variables(running: &VmRunning) -> Vec<Variable> {
    vec![
        Variable {
            name: "scanCount".to_string(),
            value: running.scan_count().to_string(),
            // The VM counter is a u64; ULINT is its IEC 61131-3 spelling.
            type_name: Some("ULINT".to_string()),
            variables_reference: 0,
        },
        Variable {
            name: "systemUptime".to_string(),
            // How long the VM has run as of the current scan cycle, rendered in
            // milliseconds. The VM tracks it whether or not the program
            // declares the uptime globals, so this shows time even for a
            // program compiled without `--allow-system-uptime-global`.
            value: (running.uptime().as_millis() as i64).to_string(),
            // The same i64 milliseconds `__SYSTEM_UP_LTIME` holds; LINT is its
            // IEC 61131-3 spelling.
            type_name: Some("LINT".to_string()),
            variables_reference: 0,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_of_when_each_section_then_matching_group() {
        assert_eq!(Group::of(Some(VarSection::Var)), Group::Locals);
        assert_eq!(Group::of(Some(VarSection::Temp)), Group::Locals);
        assert_eq!(Group::of(Some(VarSection::Input)), Group::Inputs);
        assert_eq!(Group::of(Some(VarSection::Output)), Group::Outputs);
        assert_eq!(Group::of(Some(VarSection::InOut)), Group::InOut);
        assert_eq!(Group::of(Some(VarSection::External)), Group::Globals);
        assert_eq!(Group::of(Some(VarSection::Global)), Group::Globals);
        assert_eq!(Group::of(None), Group::Locals);
    }

    #[test]
    fn from_reference_when_scope_reference_then_same_handle() {
        let innermost = Handle::Frame {
            frame: usize::from(u16::MAX),
            group: Group::Globals,
        };
        assert_eq!(
            Handle::from_reference(innermost.reference()),
            Some(innermost)
        );
        assert!(innermost.reference() < 1 << 20);

        let caller = Handle::Frame {
            frame: 1,
            group: Group::Locals,
        };
        assert_eq!(Handle::from_reference(caller.reference()), Some(caller));
        assert_eq!(Handle::from_reference(1), Some(Handle::Unnamed));
        assert_eq!(Handle::from_reference(2), Some(Handle::Runtime));
    }

    #[test]
    fn from_reference_when_below_every_scope_then_none() {
        assert_eq!(Handle::from_reference(0), None);
        assert_eq!(Handle::from_reference(i64::MIN), None);
    }
}
