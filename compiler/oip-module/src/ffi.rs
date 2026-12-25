//! The module's boundary with OIP: its exports, its imports, and the two
//! regions of memory `ironplcc` and OIP reach by address.
//!
//! This is the only module in IronPLC allowed `unsafe`
//! (ADR-0081): a Wasm export needs an unmangled symbol, and calling an import
//! is an `unsafe` operation. Every item here is a thin shim over the safe
//! [`Instance`](crate::controller::Instance); none holds any logic of its own.

#![allow(unsafe_code)]

use core::cell::RefCell;
use core::sync::atomic::{AtomicU8, Ordering};

use crate::controller::{Fault, Image, Instance};
use crate::{IMAGE_SIZE, OIP_INTERFACE_VERSION, PAYLOAD_REGION_SIZE};

/// The region `ironplcc` writes the payload into, with a data segment it adds
/// to the wrapper. Zeroed, so it costs nothing in the `.wasm` file; atomic,
/// so the compiler assumes nothing about bytes the data segment wrote.
// SAFETY: the symbol is exported under a name nothing else in the module
// defines, so it cannot clash; it is only ever read through atomics.
#[unsafe(export_name = "oip_payload_region")]
static PAYLOAD_REGION: [AtomicU8; PAYLOAD_REGION_SIZE] =
    [const { AtomicU8::new(0) }; PAYLOAD_REGION_SIZE];

/// The I/O image: OIP writes inputs here before a scan and reads outputs
/// after it, at the addresses the manifest gives.
// SAFETY: as for `PAYLOAD_REGION`; OIP writes it only between calls.
#[unsafe(export_name = "oip_image_region")]
static IMAGE_REGION: [AtomicU8; IMAGE_SIZE] = [const { AtomicU8::new(0) }; IMAGE_SIZE];

#[link(wasm_import_module = "oip")]
unsafe extern "C" {
    /// Nanoseconds since `oip_init`, in OIP's simulated time.
    safe fn now_ns() -> i64;
    /// Stops the program; does not return. `text` is UTF-8.
    fn fault(code: i32, text: *const u8, length: i32);
}

thread_local! {
    /// The module's one instance. OIP runs a module single-threaded.
    static INSTANCE: RefCell<Instance> = RefCell::new(Instance::default());
}

/// The I/O image, reached through atomics.
struct Region;

impl Image for Region {
    fn load(&self, offset: usize, out: &mut [u8]) {
        for (byte, cell) in out.iter_mut().zip(&IMAGE_REGION[offset..]) {
            *byte = cell.load(Ordering::Relaxed);
        }
    }

    fn store(&mut self, offset: usize, bytes: &[u8]) {
        for (byte, cell) in bytes.iter().zip(&IMAGE_REGION[offset..]) {
            cell.store(*byte, Ordering::Relaxed);
        }
    }
}

/// Reports `fault` to OIP, which stops the program.
fn raise(fault_info: &Fault) -> ! {
    let length = i32::try_from(fault_info.text.len()).unwrap_or(i32::MAX);
    // SAFETY: the pointer and length describe `fault_info.text`, which lives
    // until the call returns; OIP reads the text and does not keep it.
    unsafe { fault(fault_info.code, fault_info.text.as_ptr(), length) };
    // `fault` does not return; should a host return anyway, trap.
    core::arch::wasm32::unreachable()
}

/// The version of OIP's controller module interface the module follows.
// SAFETY: the name is the one OIP's interface defines, and no other symbol
// in the module has it.
#[unsafe(no_mangle)]
pub extern "C" fn oip_interface() -> i32 {
    OIP_INTERFACE_VERSION
}

/// Loads the program and runs its initialization.
// SAFETY: as for `oip_interface`.
#[unsafe(no_mangle)]
pub extern "C" fn oip_init() {
    let payload: Vec<u8> = PAYLOAD_REGION
        .iter()
        .map(|cell| cell.load(Ordering::Relaxed))
        .collect();
    let result = INSTANCE.with(|instance| instance.borrow_mut().init(&payload, &mut Region));
    if let Err(fault_info) = result {
        raise(&fault_info);
    }
}

/// Runs one scan of the task at `index` in the manifest's `tasks`.
// SAFETY: as for `oip_interface`.
#[unsafe(no_mangle)]
pub extern "C" fn oip_run_task(index: i32) {
    let now = now_ns();
    let result = INSTANCE.with(|instance| instance.borrow_mut().run_task(index, now, &mut Region));
    if let Err(fault_info) = result {
        raise(&fault_info);
    }
}
