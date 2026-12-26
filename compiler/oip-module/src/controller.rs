//! Running the program for OIP: starting it, running a task, and moving
//! values between the I/O image and the VM.
//!
//! Nothing here touches Wasm. The image is reached through [`Image`], so the
//! same code runs in the module and in this crate's host tests.

use core::time::Duration;

use ironplc_container::Container;
use ironplc_vm::error::Trap;
use ironplc_vm::{Clock, FaultContext, FaultLocation, RunTaskError, Vm, VmBuffers, VmRunning};
use ironplc_vm_variables::{AccessError, Value, Variable, Variables};

use crate::encoding::Encoding;
use crate::payload::{Payload, Scope};

/// Fault code for a payload that does not decode or a container that does
/// not parse.
pub const FAULT_BAD_PAYLOAD: i32 = 100;
/// Fault code for a task index that names no task.
pub const FAULT_NO_SUCH_TASK: i32 = 101;
/// Fault code for a value OIP wrote that the variable does not take.
pub const FAULT_WRITE_REFUSED: i32 = 102;

/// The bytes OIP reads and writes.
pub trait Image {
    /// Copies the bytes at `offset` into `out`.
    fn load(&self, offset: usize, out: &mut [u8]);
    /// Copies `bytes` to `offset`.
    fn store(&mut self, offset: usize, bytes: &[u8]);
}

/// Why the program stopped, as the module reports it through `fault`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub code: i32,
    pub text: String,
}

/// A clock that always reads zero.
///
/// OIP's time does not advance during a scan, so no clock OIP could supply
/// would measure a scan as taking any time. Reading zero turns the watchdog
/// off; fuel bounds a scan instead (REQ-OIP-oip-module-022).
struct ZeroClock;

impl Clock for ZeroClock {
    fn now(&mut self) -> Duration {
        Duration::ZERO
    }
}

/// A variable the image holds, and the bytes the module last stored for it.
struct Bound {
    variable: Variable,
    offset: usize,
    encoding: Encoding,
    shadow: Vec<u8>,
}

/// A started program.
pub struct Controller {
    vm: VmRunning<'static>,
    /// The program the VM runs, kept to name the task a trap happened in
    /// (REQ-OIP-oip-module-031).
    container: &'static Container,
    bound: Vec<Bound>,
    /// The fuel each scan gets, from the payload (REQ-OIP-oip-module-020).
    fuel_per_scan: u64,
}

impl Controller {
    /// Decodes `payload`, loads and initializes its program, and stores
    /// every listed variable's value in the image (REQ-OIP-oip-module-005).
    ///
    /// The container and the VM's buffers are leaked: OIP starts an instance
    /// once and never ends it from inside, so they live as long as the
    /// module's memory does, and the running VM can borrow them.
    pub fn start(payload: &[u8], image: &mut impl Image) -> Result<Controller, Fault> {
        let payload = Payload::decode(payload).map_err(|e| Fault {
            code: FAULT_BAD_PAYLOAD,
            text: format!("the module's payload is not valid: {e}"),
        })?;
        let fuel_per_scan = payload.fuel_per_scan;
        let container =
            Container::read_from(&mut payload.container.as_slice()).map_err(|e| Fault {
                code: FAULT_BAD_PAYLOAD,
                text: format!("the module's program is not a valid container: {e:?}"),
            })?;
        let container: &'static Container = Box::leak(Box::new(container));
        let bufs: &'static mut VmBuffers =
            Box::leak(Box::new(VmBuffers::from_container(container)));

        let variables = Variables::new(container).map_err(|e| Fault {
            code: FAULT_BAD_PAYLOAD,
            text: format!("the module's program lists no variables: {e}"),
        })?;
        let mut bound = Vec::with_capacity(payload.variables.len());
        for entry in payload.variables {
            let found = match entry.scope {
                Scope::Instance(position) => variables.find_in(usize::from(position), &entry.name),
                Scope::Global => variables.find(&entry.name),
            };
            let variable = found.map_err(|e| Fault {
                code: FAULT_BAD_PAYLOAD,
                text: format!("the module's payload names a variable its program lacks: {e}"),
            })?;
            bound.push(Bound {
                variable,
                offset: entry.offset as usize,
                encoding: entry.encoding,
                shadow: vec![0; entry.encoding.size()],
            });
        }

        let mut ready = Vm::new().load(container, bufs).map_err(|trap| Fault {
            code: trap_code(&trap),
            text: format!("{}: the VM refused the program: {trap}", trap.v_code()),
        })?;
        ready.set_fuel(Some(fuel_per_scan));
        let vm = ready
            .start()
            .map_err(|ctx| fault_for(container, &ctx, "initialization"))?;

        let mut controller = Controller {
            vm,
            container,
            bound,
            fuel_per_scan,
        };
        controller.store_outputs(image)?;
        Ok(controller)
    }

    /// Runs task `index` once at `now_ns`, moving OIP's changes into the VM
    /// before the scan and every value out after it.
    pub fn run_task(
        &mut self,
        index: i32,
        now_ns: i64,
        image: &mut impl Image,
    ) -> Result<(), Fault> {
        let task = usize::try_from(index)
            .ok()
            .filter(|i| *i < self.vm.tasks().count())
            .ok_or_else(|| Fault {
                code: FAULT_NO_SUCH_TASK,
                text: format!("oip_run_task({index}) names no task"),
            })?;

        self.load_inputs(image)?;

        let uptime = Duration::from_nanos(u64::try_from(now_ns).unwrap_or(0));
        self.vm.set_fuel(Some(self.fuel_per_scan));
        let container = self.container;
        self.vm
            .run_task(task, uptime, &mut ZeroClock)
            .map_err(|e| match e {
                RunTaskError::Fault(ctx) => fault_for(container, &ctx, "a scan"),
                other => Fault {
                    code: FAULT_NO_SUCH_TASK,
                    text: format!("oip_run_task({index}) did not run: {other}"),
                },
            })?;

        self.store_outputs(image)
    }

    /// The fuel left from the last initialization or scan.
    pub fn fuel(&self) -> Option<u64> {
        self.vm.fuel()
    }

    /// Writes to the VM each writable variable whose bytes OIP changed since
    /// the module last stored them (REQ-OIP-oip-module-012).
    fn load_inputs(&mut self, image: &mut impl Image) -> Result<(), Fault> {
        for b in &mut self.bound {
            if !b.variable.is_writable() {
                continue;
            }
            let mut now = vec![0u8; b.encoding.size()];
            image.load(b.offset, &mut now);
            if now == b.shadow {
                continue;
            }
            let refused = |reason: String| Fault {
                code: FAULT_WRITE_REFUSED,
                text: format!(
                    "the value written to {} is not one it takes: {reason}",
                    b.variable.name()
                ),
            };
            let value = b
                .encoding
                .decode(&now)
                .map_err(|_| refused("its bytes encode no value of its type".into()))?;
            b.variable
                .write(&mut self.vm, &value)
                .map_err(|e: AccessError| refused(e.to_string()))?;
            b.shadow = now;
        }
        Ok(())
    }

    /// Stores every variable's value in the image and its shadow
    /// (REQ-OIP-oip-module-013).
    fn store_outputs(&mut self, image: &mut impl Image) -> Result<(), Fault> {
        for b in &mut self.bound {
            let value = b.variable.read(&self.vm).map_err(|e| Fault {
                code: FAULT_BAD_PAYLOAD,
                text: format!("{} could not be read: {e}", b.variable.name()),
            })?;
            let value = as_number(&b.variable, value);
            let mut bytes = vec![0u8; b.encoding.size()];
            b.encoding.encode(&value, &mut bytes).map_err(|_| Fault {
                code: FAULT_BAD_PAYLOAD,
                text: format!("{} holds a value OIP cannot store", b.variable.name()),
            })?;
            image.store(b.offset, &bytes);
            b.shadow = bytes;
        }
        Ok(())
    }
}

/// An enumeration's member as the number its storage holds for it, which is
/// how the image shows an enumeration; any other value as it is. OIP writes
/// the number back, which `Variable::write` takes as well as the name.
fn as_number(variable: &Variable, value: Value) -> Value {
    let Value::Enumerated(name) = &value else {
        return value;
    };
    variable
        .enumeration_members()
        .and_then(|mut members| members.find(|(member, _)| member.eq_ignore_ascii_case(name)))
        .map(|(_, number)| Value::Int(i128::from(number)))
        .unwrap_or(value)
}

/// The fault code OIP gets for `trap` (REQ-OIP-oip-module-030): the codes
/// OIP defines for division by zero and an index out of bounds, and the
/// number of the V code for any other.
pub fn trap_code(trap: &Trap) -> i32 {
    match trap {
        Trap::DivideByZero => 1,
        Trap::ArrayIndexOutOfBounds { .. } => 2,
        other => other
            .v_code()
            .trim_start_matches('V')
            .parse()
            .unwrap_or(4000),
    }
}

/// The fault for a trap in `during` (REQ-OIP-oip-module-031), naming where
/// it happened as [`FaultLocation`] does for `ironplcvm` and the playground:
/// `V4010: <message> (task 0 Fast, instance 0, during a scan)`.
fn fault_for(container: &Container, ctx: &FaultContext, during: &str) -> Fault {
    let location = FaultLocation::new(container, ctx.task_id, ctx.instance_id);
    Fault {
        code: trap_code(&ctx.trap),
        text: format!(
            "{}: {} ({location}, during {during})",
            ctx.trap.v_code(),
            ctx.trap
        ),
    }
}

/// One instance of the module, as OIP sees it: not started, running, or
/// stopped by a fault.
#[derive(Default)]
pub enum Instance {
    #[default]
    NotStarted,
    Running(Box<Controller>),
    Faulted(Fault),
}

impl Instance {
    /// What `oip_init` does: starts the program, or records the fault.
    pub fn init(&mut self, payload: &[u8], image: &mut impl Image) -> Result<(), Fault> {
        let result = Controller::start(payload, image);
        self.settle(result.map(|c| Instance::Running(Box::new(c))))
    }

    /// What `oip_run_task` does. Once a fault has stopped the program, every
    /// call raises the same fault again without running anything
    /// (REQ-OIP-oip-module-006).
    pub fn run_task(
        &mut self,
        index: i32,
        now_ns: i64,
        image: &mut impl Image,
    ) -> Result<(), Fault> {
        let result = match self {
            Instance::Running(controller) => controller.run_task(index, now_ns, image),
            Instance::Faulted(fault) => return Err(fault.clone()),
            Instance::NotStarted => Err(Fault {
                code: FAULT_BAD_PAYLOAD,
                text: "oip_run_task was called before oip_init".into(),
            }),
        };
        match result {
            Ok(()) => Ok(()),
            Err(fault) => self.settle(Err(fault)),
        }
    }

    fn settle(&mut self, next: Result<Instance, Fault>) -> Result<(), Fault> {
        match next {
            Ok(next) => {
                *self = next;
                Ok(())
            }
            Err(fault) => {
                *self = Instance::Faulted(fault.clone());
                Err(fault)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_container::TaskId;
    use spec_test_macro::spec_test;

    #[spec_test(REQ_OIP_oip_module_022)]
    fn zero_clock_when_read_then_zero() {
        let mut clock = ZeroClock;
        assert_eq!(clock.now(), Duration::ZERO);
        assert_eq!(clock.now(), Duration::ZERO);
    }

    #[spec_test(REQ_OIP_oip_module_030)]
    fn trap_code_when_each_trap_then_oip_code_or_v_number() {
        assert_eq!(trap_code(&Trap::DivideByZero), 1);
        assert_eq!(
            trap_code(&Trap::ArrayIndexOutOfBounds {
                var_index: ironplc_container::VarIndex::new(0),
                index: 9,
                total_elements: 3,
            }),
            2
        );
        assert_eq!(trap_code(&Trap::OutOfFuel), 4010);
        assert_eq!(trap_code(&Trap::WatchdogTimeout(TaskId::new(0))), 4003);
    }

    #[spec_test(REQ_OIP_oip_module_006)]
    fn instance_when_not_started_then_run_task_faults() {
        let mut instance = Instance::default();
        struct Empty;
        impl Image for Empty {
            fn load(&self, _: usize, _: &mut [u8]) {}
            fn store(&mut self, _: usize, _: &[u8]) {}
        }
        let fault = instance.run_task(0, 0, &mut Empty).unwrap_err();
        assert_eq!(fault.code, FAULT_BAD_PAYLOAD);
    }
}
