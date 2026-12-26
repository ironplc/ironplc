//! Debug hook trait for instruction-level instrumentation.
//!
//! The VM's instruction dispatch loop calls
//! [`DebugHook::before_instruction`] before executing each opcode. This
//! provides a single, well-defined extension point for debuggers, profilers,
//! tracers, and breakpoint handlers — without forcing every consumer of the
//! VM to pay for the feature.
//!
//! ## Zero-cost when unused
//!
//! [`NoopDebugHook`] is a zero-sized type whose
//! [`before_instruction`](DebugHook::before_instruction) is `#[inline(always)]`
//! and has an empty body. When the VM is monomorphized over `NoopDebugHook`
//! the optimizer eliminates the call entirely, so VMs that do not need
//! instruction-level callbacks pay no runtime cost.
//!
//! Custom hooks (e.g. a breakpoint table or tracer) implement [`DebugHook`]
//! on their own type. The VM is generic over the hook type, so each hook
//! gets its own monomorphized dispatch loop.

use core::convert::Infallible;

use ironplc_container::FunctionId;

use crate::debug::PauseReason;

/// What the VM should do after the hook has inspected the upcoming
/// instruction.
///
/// Returned from [`DebugHook::before_instruction`] on every opcode. `P` is
/// the hook's [`DebugHook::Pause`] type: why it stopped the VM.
/// [`NoopDebugHook`] always returns [`HookAction::Continue`] from an
/// `#[inline(always)]` body so the monomorphised hot path stays branch-free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookAction<P = PauseReason> {
    /// Execute the instruction normally.
    Continue,
    /// Stop *before* executing the instruction at `(function_id, pc)`.
    /// The frame stack is left intact so execution can resume from here.
    Pause(P),
}

/// A trait invoked by the VM before executing each instruction and around
/// each call/return.
///
/// Implementations may inspect or react to the upcoming instruction —
/// for example, by checking a breakpoint table, recording a trace, or
/// pausing for a debugger. Implementations must not mutate the VM's
/// state through side channels; they only see the function id, program
/// counter, and opcode byte.
pub trait DebugHook {
    /// Why this hook stops the VM, carried by [`HookAction::Pause`].
    ///
    /// A hook that never pauses uses [`Infallible`], as [`NoopDebugHook`]
    /// does. The dispatch loop's paused outcome then has no value, so a
    /// driver of that hook matches it away with `match never {}` instead of
    /// handling a pause the type system has ruled out. A hook that pauses
    /// uses [`PauseReason`], which the debug driver reports.
    type Pause;

    /// Called immediately before the instruction at `pc` (with opcode
    /// byte `op`) is executed inside the function identified by
    /// `function_id`.
    ///
    /// `pc` is the byte offset of the opcode within the bytecode of
    /// `function_id` (i.e. the position of `op` itself, not the position
    /// of the next byte to be read). Together with `function_id`, the
    /// pair uniquely identifies the instruction across nested CALL /
    /// FB_CALL frames, so a consumer can perform e.g.
    /// `DebugSection::lookup_source_location(function_id, pc)`.
    ///
    /// Returning [`HookAction::Pause`] stops the VM *before* the
    /// instruction executes; `pc` is written back to the top frame so
    /// the same instruction re-executes when the VM is resumed.
    fn before_instruction(
        &mut self,
        function_id: FunctionId,
        pc: usize,
        op: u8,
    ) -> HookAction<Self::Pause>;

    /// Called after the hook approves a `CALL` / `FB_CALL` instruction and
    /// just before the callee frame is pushed. Default: no-op.
    ///
    /// Lets a hook track call depth without reaching into the VM's frame
    /// stack.
    fn before_call(&mut self, _callee: FunctionId) {}

    /// Called just after a frame is popped (`RET` / `RET_VOID` /
    /// fall-off-the-end). `returning_to` is the function the VM is
    /// resuming in, or `None` if the outermost frame just returned.
    /// Default: no-op.
    fn after_return(&mut self, _returning_to: Option<FunctionId>) {}

    /// Whether a step is still in flight when the scan ends: the user asked to
    /// run out the scan cycle, or stepped off the scan's last line.
    ///
    /// That is the one stop a hook cannot report on its own, because it is a
    /// scan boundary rather than an instruction. The driver
    /// ([`run_round_debug`](crate::VmRunning::run_round_debug)) asks this once
    /// per completed scan and reports
    /// [`RoundOutcome::PausedAfterScan`](crate::RoundOutcome::PausedAfterScan)
    /// when it holds. Default: `false`, so a hook that does not step never
    /// interrupts the run loop.
    fn step_in_flight(&self) -> bool {
        false
    }
}

/// A no-op [`DebugHook`] used by default. Zero-sized; the empty
/// `before_instruction` is always inlined and compiles to nothing.
///
/// Its [`Pause`](DebugHook::Pause) type is [`Infallible`]: it cannot pause,
/// and the type says so.
#[derive(Default, Clone, Copy, Debug)]
pub struct NoopDebugHook;

impl DebugHook for NoopDebugHook {
    type Pause = Infallible;

    #[inline(always)]
    fn before_instruction(
        &mut self,
        _function_id: FunctionId,
        _pc: usize,
        _op: u8,
    ) -> HookAction<Infallible> {
        HookAction::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[test]
    fn noop_debug_hook_when_called_then_continues() {
        let mut hook = NoopDebugHook;
        assert_eq!(
            hook.before_instruction(FunctionId::INIT, 0, 1),
            HookAction::Continue
        );
        assert_eq!(
            hook.before_instruction(FunctionId::SCAN, usize::MAX, u8::MAX),
            HookAction::Continue
        );
    }

    #[test]
    fn custom_debug_hook_when_called_then_records_each_instruction() {
        struct RecordingHook {
            events: Vec<(FunctionId, usize, u8)>,
        }
        impl DebugHook for RecordingHook {
            type Pause = PauseReason;

            fn before_instruction(
                &mut self,
                function_id: FunctionId,
                pc: usize,
                op: u8,
            ) -> HookAction {
                self.events.push((function_id, pc, op));
                HookAction::Continue
            }
        }
        let mut hook = RecordingHook { events: Vec::new() };
        hook.before_instruction(FunctionId::SCAN, 0, 0x10);
        hook.before_instruction(FunctionId::new(2), 2, 0x11);
        assert_eq!(
            hook.events,
            vec![(FunctionId::SCAN, 0, 0x10), (FunctionId::new(2), 2, 0x11),]
        );
    }

    #[test]
    fn custom_debug_hook_when_pausing_then_returns_pause_action() {
        use crate::debug::BreakpointId;
        struct PausingHook;
        impl DebugHook for PausingHook {
            type Pause = PauseReason;

            fn before_instruction(&mut self, _f: FunctionId, _pc: usize, _op: u8) -> HookAction {
                HookAction::Pause(PauseReason::Breakpoint(BreakpointId(7)))
            }
        }
        let mut hook = PausingHook;
        assert_eq!(
            hook.before_instruction(FunctionId::SCAN, 0, 0x10),
            HookAction::Pause(PauseReason::Breakpoint(BreakpointId(7)))
        );
    }
}
