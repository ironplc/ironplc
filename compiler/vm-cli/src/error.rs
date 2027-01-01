//! VM error types with V-codes for user-facing error reporting.

use std::fmt;

use ironplc_cli_support::problem_report::Problem;
use ironplc_vm::error::Trap;
use ironplc_vm::FaultLocation;

// V6xxx code constants are generated from resources/problem-codes.csv. Some
// codes (the DAP launch codes V6008–V6010) are consumed only by the
// `ironplcvmd` binary, so they are dead in this binary — the allow keeps that
// from warning while the constants stay re-exported at `error::*`.
#[allow(dead_code)]
mod io_codes {
    include!(concat!(env!("OUT_DIR"), "/io_codes.rs"));
}
pub use io_codes::*;

/// Exit code for file system / IO errors.
const IO_EXIT_CODE: u8 = 2;

/// A user-facing VM error with a V-code and category exit code.
pub struct VmError {
    v_code: &'static str,
    exit_code: u8,
    message: String,
}

impl VmError {
    /// Creates a `VmError` from a runtime trap at `location`.
    pub fn from_trap(trap: &Trap, location: FaultLocation<'_>) -> Self {
        VmError {
            v_code: trap.v_code(),
            exit_code: trap.exit_code(),
            message: format!("runtime error: {trap} ({location})"),
        }
    }

    /// Creates a `VmError` from a trap raised when loading a container,
    /// before any task or program instance exists.
    pub fn from_load_trap(trap: &Trap) -> Self {
        VmError {
            v_code: trap.v_code(),
            exit_code: trap.exit_code(),
            message: format!("runtime error: {trap}"),
        }
    }

    /// Creates a `VmError` for a file system or IO error.
    pub fn io(v_code: &'static str, message: String) -> Self {
        VmError {
            v_code,
            exit_code: IO_EXIT_CODE,
            message,
        }
    }

    /// Converts the error to report it to another program. It has no
    /// location because it does not say which line raised it.
    #[allow(dead_code)] // `ironplcvmd` reports errors over its own protocol.
    pub fn to_problem(&self) -> Problem {
        Problem {
            code: self.v_code.to_string(),
            summary: None,
            message: self.message.clone(),
            location: None,
            related: vec![],
        }
    }

    /// Returns the process exit code for this error's category.
    pub fn exit_code(&self) -> u8 {
        self.exit_code
    }
}

impl fmt::Display for VmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} - {}", self.v_code, self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_container::{InstanceId, TaskId};

    /// A trap location in task `task_id`, instance `instance_id`, with the
    /// task named `task_name` if given.
    fn location(task_id: u16, task_name: Option<&str>, instance_id: u16) -> FaultLocation<'_> {
        FaultLocation {
            task_id: TaskId::new(task_id),
            task_name,
            instance_id: InstanceId::new(instance_id),
        }
    }

    #[test]
    fn from_trap_when_divide_by_zero_then_v4001_exit_1() {
        let err = VmError::from_trap(&Trap::DivideByZero, location(0, None, 0));
        assert_eq!(err.exit_code(), 1);
        assert!(err.to_string().starts_with("V4001"));
    }

    #[test]
    fn from_load_trap_when_zero_call_depth_then_v9017_without_task_context() {
        let err = VmError::from_load_trap(&Trap::ZeroCallDepth);
        assert_eq!(err.exit_code(), Trap::ZeroCallDepth.exit_code());
        let text = err.to_string();
        assert!(text.starts_with("V9017"));
        assert!(!text.contains("task"));
    }

    #[test]
    fn io_when_file_open_then_v6001_exit_2() {
        let err = VmError::io(FILE_OPEN, "test".to_string());
        assert_eq!(err.exit_code(), 2);
        assert!(err.to_string().starts_with("V6001"));
    }

    #[test]
    fn display_when_trap_then_includes_context() {
        let err = VmError::from_trap(&Trap::DivideByZero, location(2, None, 5));
        assert_eq!(
            err.to_string(),
            "V4001 - runtime error: divide by zero (task 2, instance 5)"
        );
    }

    #[test]
    fn display_when_trap_in_named_task_then_includes_task_name() {
        let err = VmError::from_trap(&Trap::DivideByZero, location(2, Some("Fast_Task"), 5));
        assert_eq!(
            err.to_string(),
            "V4001 - runtime error: divide by zero (task 2 Fast_Task, instance 5)"
        );
    }
}
