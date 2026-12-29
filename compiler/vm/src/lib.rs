// Production code must have no reachable panic path (compiler-standards.md,
// Rust Best Practices). The lints are off under `test-support`, whose
// helpers are meant to panic; `just lint` enforces them with a `--lib`
// pass, which builds without that feature.
#![cfg_attr(
    not(feature = "test-support"),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented,
        clippy::panic_in_result_fn
    )
)]

pub(crate) mod bcd;
mod buffers;
pub(crate) mod builtin;
mod clock;
pub mod debug;
pub mod debug_hook;
pub mod error;
mod fault_location;
pub(crate) mod frame_stack;
pub mod freewheeling;
mod fuel;
pub(crate) mod indirect;
pub(crate) mod intrinsic;
pub(crate) mod intrinsic_id;
mod load_check;
mod num_to_str;
#[cfg(feature = "profiling")]
mod profile;
pub(crate) mod region;
pub(crate) mod scheduler;
pub(crate) mod stack;
pub(crate) mod str_to_num;
pub(crate) mod str_to_real;
pub(crate) mod string_array;
pub(crate) mod string_ops;
mod temporal_to_str;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub(crate) mod variable_table;
mod vm;

pub use buffers::VmBuffers;
pub use clock::Clock;
pub use debug::{BreakpointId, BreakpointTable, DebuggerHook, PauseReason, StepMode};
pub use debug_hook::{DebugHook, HookAction, NoopDebugHook};
pub use error::StringPreview;
pub use fault_location::FaultLocation;
pub use frame_stack::{FbCallReturn, Frame, FrameStack};
pub use freewheeling::{
    has_freewheeling_task, interval_from_ms, interval_us, resolve_cycle_time, IntervalError,
    DEFAULT_FREEWHEELING_INTERVAL, MAX_FREEWHEELING_INTERVAL,
};
pub use ironplc_container::Slot;
#[cfg(feature = "profiling")]
pub use profile::InstructionProfile;
pub use scheduler::{ProgramInstanceState, TaskState};
pub use vm::{
    AdvanceError, AdvanceOutcome, ExecuteOutcome, FaultContext, Phase, RoundOutcome, RunTaskError,
    TaskInfo, TaskStatus, VariableView, Vm, VmFaulted, VmReady, VmRunning, VmStopped,
};

/// Spec-conformance requirements generated from the design documents
/// `vm/build.rs` lists, for the `#[spec_test(...)]` unit tests in `src/`.
#[cfg(test)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}
