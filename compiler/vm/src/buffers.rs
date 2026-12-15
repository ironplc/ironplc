use ironplc_container::{Container, FunctionId, VarIndex};

use crate::error::Trap;
use crate::frame_stack::Frame;
use crate::scheduler::{ProgramInstanceState, TaskState};
use crate::variable_table::VariableScope;
use crate::VariableView;
use ironplc_container::Slot;

/// Heap-allocated buffers that back a VM instance.
///
/// Every VM execution needs a set of mutable buffers for the stack, variables,
/// data region, temporary storage, task states, program instances, a
/// ready-list, and a call-frame stack. This struct bundles them together so
/// callers do not need to repeat the allocation boilerplate.
///
/// Construct with [`VmBuffers::from_container`], which sizes each buffer
/// according to the [`Container`] header and task table.
#[derive(Debug)]
pub struct VmBuffers {
    pub stack: Vec<Slot>,
    pub vars: Vec<Slot>,
    pub data_region: Vec<u8>,
    pub temp_buf: Vec<u8>,
    pub tasks: Vec<TaskState>,
    pub programs: Vec<ProgramInstanceState>,
    pub ready: Vec<usize>,
    pub frames: Vec<Frame>,
}

impl VmBuffers {
    /// Allocate buffers sized for the given container.
    pub fn from_container(container: &Container) -> Self {
        let h = &container.header;
        let task_count = container.task_table.tasks.len();
        let program_count = container.task_table.programs.len();
        let temp_buf_total = h.num_temp_bufs as usize * h.max_temp_buf_bytes as usize;
        let zero_frame = Frame {
            function_id: FunctionId::new(0),
            pc: 0,
            scope: VariableScope {
                shared_globals_size: 0,
                instance_offset: 0,
                instance_count: 0,
            },
            temp_alloc_mark: 0,
            fb_return: None,
        };
        VmBuffers {
            stack: vec![Slot::default(); h.max_stack_depth as usize],
            vars: vec![Slot::default(); h.num_variables as usize],
            data_region: vec![0u8; h.data_region_bytes as usize],
            temp_buf: vec![0u8; temp_buf_total],
            tasks: vec![TaskState::default(); task_count],
            programs: vec![ProgramInstanceState::default(); program_count],
            ready: vec![0usize; task_count.max(1)],
            // Size the call-frame stack from the container's declared
            // worst-case depth. Codegen writes that depth from the
            // static call graph and always declares at least one frame.
            // A declared depth of 0 yields an empty buffer; such a
            // container is rejected by `Vm::load` with
            // `Trap::ZeroCallDepth` before any code runs.
            frames: vec![zero_frame; h.max_call_depth as usize],
        }
    }
}

/// The variables as the buffers hold them, which is what an init that trapped
/// leaves: [`VmReady::start`](crate::VmReady::start) gives back no VM then,
/// only these buffers.
impl VariableView for VmBuffers {
    fn num_variables(&self) -> u16 {
        // `from_container` sizes `vars` from the header's u16 count.
        u16::try_from(self.vars.len()).unwrap_or(u16::MAX)
    }

    fn read_variable_raw(&self, index: VarIndex) -> Result<u64, Trap> {
        self.vars
            .get(usize::from(index.raw()))
            .map(|slot| slot.as_u64())
            .ok_or(Trap::InvalidVariableIndex(index))
    }

    fn data_region(&self) -> &[u8] {
        &self.data_region
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::single_function_container;

    #[test]
    fn read_variable_raw_when_buffers_hold_slot_then_returns_its_bits() {
        let container = single_function_container(&[], 2, &[]);
        let mut bufs = VmBuffers::from_container(&container);
        bufs.vars[1] = Slot::from_i64(-7);

        assert_eq!(bufs.num_variables(), 2);
        assert_eq!(
            bufs.read_variable_raw(VarIndex::new(1)),
            Ok(Slot::from_i64(-7).as_u64())
        );
    }

    #[test]
    fn read_variable_raw_when_index_past_variables_then_invalid_variable_index() {
        let container = single_function_container(&[], 2, &[]);
        let bufs = VmBuffers::from_container(&container);

        assert_eq!(
            bufs.read_variable_raw(VarIndex::new(2)),
            Err(Trap::InvalidVariableIndex(VarIndex::new(2)))
        );
    }
}
