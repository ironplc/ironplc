//! Where a trap happened, as a host reports it.

use core::fmt;

use ironplc_container::{Container, InstanceId, TaskId};

/// The task and program instance a trap happened in, for a fault report.
///
/// Hosts build one from a [`FaultContext`](crate::FaultContext) or a
/// [`VmFaulted`](crate::VmFaulted) and the container they loaded, so every
/// host names the place the same way. Its [`Display`](fmt::Display) form is
/// `task 0 Fast_Task, instance 0`, or `task 0, instance 0` when the
/// container records no name for the task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaultLocation<'a> {
    /// The task the trap happened in.
    pub task_id: TaskId,
    /// The task's name, from the container's TASK_NAME debug sub-table;
    /// `None` when it records none.
    pub task_name: Option<&'a str>,
    /// The program instance the trap happened in.
    pub instance_id: InstanceId,
}

impl<'a> FaultLocation<'a> {
    /// The location of a trap in task `task_id` and program instance
    /// `instance_id`, naming the task as `container` records it.
    pub fn new(container: &'a Container, task_id: TaskId, instance_id: InstanceId) -> Self {
        FaultLocation {
            task_id,
            task_name: container.task_name(task_id),
            instance_id,
        }
    }
}

impl fmt::Display for FaultLocation<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task {}", self.task_id)?;
        if let Some(name) = self.task_name {
            write!(f, " {name}")?;
        }
        write!(f, ", instance {}", self.instance_id)
    }
}

#[cfg(test)]
mod tests {
    use ironplc_container::test_support::freewheeling_task;
    use ironplc_container::{ContainerBuilder, InstanceId, TaskId, TaskNameEntry};

    use super::FaultLocation;

    #[test]
    fn display_when_task_named_then_gives_id_then_name() {
        let container = ContainerBuilder::new()
            .add_task(freewheeling_task(2, 0, 0))
            .add_task_name(TaskNameEntry {
                task_index: 0,
                name: "Fast_Task".to_string(),
            })
            .build();

        let location = FaultLocation::new(&container, TaskId::new(2), InstanceId::new(5));

        assert_eq!(location.to_string(), "task 2 Fast_Task, instance 5");
    }

    #[test]
    fn display_when_task_unnamed_then_gives_ids_only() {
        let container = ContainerBuilder::new()
            .add_task(freewheeling_task(2, 0, 0))
            .build();

        let location = FaultLocation::new(&container, TaskId::new(2), InstanceId::new(5));

        assert_eq!(location.task_name, None);
        assert_eq!(location.to_string(), "task 2, instance 5");
    }
}
