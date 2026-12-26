//! The WebAssembly controller module IronPLC writes for the Open Industry
//! Project (OIP) simulator.
//!
//! Built for `wasm32-unknown-unknown`, this crate is a wrapper around the VM
//! that follows OIP's controller module interface, version 1. `ironplcc`
//! embeds the built wrapper and adds the program to it
//! (`specs/design/oip-controller-module.md`, ADR-0080). Built for the host, it
//! provides the payload format and the encodings `ironplc-oip` writes, and
//! runs its own tests.

pub mod controller;
pub mod encoding;
#[cfg(target_arch = "wasm32")]
mod ffi;
pub mod payload;

/// The size of the region that holds the payload, in bytes.
pub const PAYLOAD_REGION_SIZE: usize = 16 << 20;

/// The size of the I/O image, in bytes.
pub const IMAGE_SIZE: usize = 1 << 20;

/// The fuel a scan gets when the compile option sets no other budget
/// (REQ-OIP-oip-035).
///
/// Fuel counts jumps and calls, not the work between them, so the time a unit
/// takes depends on the program. In Node (V8), a loop whose body holds 18
/// assignments spent between 0.44 and 0.75 million units a second, and a tight
/// loop about 10 million. This budget keeps the heavier loop to about 0.6 s at
/// the slowest rate measured, a third of the 2 s after which OIP abandons a
/// scan (`specs/design/oip-controller-module.md` §2.5).
pub const DEFAULT_FUEL_PER_SCAN: u64 = 250_000;

/// The version of OIP's controller module interface the module follows
/// (REQ-OIP-oip-031).
pub const OIP_INTERFACE_VERSION: i32 = 1;

/// Spec-conformance requirements generated from
/// `specs/design/oip-controller-module.md`. Referenced by
/// `#[spec_test(REQ_OIP_oip_module_NNN)]`. See `build.rs`.
#[cfg(test)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}
