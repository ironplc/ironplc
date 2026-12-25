//! Writes an IronPLC program as a controller module and manifest for the
//! Open Industry Project (OIP) simulator.
//!
//! The module is the wrapper `ironplc-oip-module` builds, with the program
//! added to it; the manifest describes its tasks and variables
//! (`specs/design/oip-controller-module.md`, ADR-0080). The output is
//! experimental, as OIP's controller module interface is.

pub mod listing;
pub mod manifest;
pub mod module;

use ironplc_container::Container;
use ironplc_ir::lowered::Program;
use ironplc_oip_module::payload::{ImageVariable, Payload, PayloadError};

use crate::listing::{list, ListingError};
use crate::manifest::ManifestInputs;
use crate::module::{compose, regions, ModuleError};

/// The prebuilt wrapper: `ironplc-oip-module` built for
/// `wasm32-unknown-unknown` by this crate's build script.
pub const WRAPPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wrapper.wasm"));

/// What a compile option can change in OIP output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OipOptions {
    /// The fuel the module gives initialization and each scan
    /// (REQ-OIP-oip-035, REQ-OIP-cli-004).
    pub fuel_per_scan: u64,
}

impl Default for OipOptions {
    fn default() -> Self {
        OipOptions {
            fuel_per_scan: ironplc_oip_module::DEFAULT_FUEL_PER_SCAN,
        }
    }
}

/// The two files OIP output is: the module and its manifest.
#[derive(Clone, Debug)]
pub struct OipOutput {
    /// The `.wasm` module.
    pub wasm: Vec<u8>,
    /// The `.json` manifest.
    pub manifest: String,
}

/// Why a program cannot be written as OIP output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OipError {
    Listing(ListingError),
    Payload(PayloadError),
    Module(ModuleError),
}

impl std::fmt::Display for OipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OipError::Listing(ListingError::NoDebugSection) => {
                write!(f, "the program has no debug information to list its variables from")
            }
            OipError::Listing(ListingError::ImageTooSmall { needed }) => write!(
                f,
                "the program's variables take {needed} bytes, more than the {} bytes of an OIP module's I/O image",
                ironplc_oip_module::IMAGE_SIZE
            ),
            OipError::Listing(ListingError::StringTooLong { name }) => write!(
                f,
                "{name} is longer than the 32,767 bytes OIP takes for a string"
            ),
            OipError::Listing(ListingError::InstanceMismatch { task_table, model }) => write!(
                f,
                "the program has {task_table} program instances but names {model}"
            ),
            OipError::Payload(e) => write!(f, "the program cannot be placed in an OIP module: {e}"),
            OipError::Module(ModuleError::PayloadTooLarge { size }) => write!(
                f,
                "the program takes {size} bytes, more than the {} bytes an OIP module holds",
                ironplc_oip_module::PAYLOAD_REGION_SIZE
            ),
            OipError::Module(ModuleError::ModuleTooLarge { size }) => write!(
                f,
                "the module would take {size} bytes, more than the {} bytes OIP loads",
                module::MAX_MODULE_SIZE
            ),
            OipError::Module(ModuleError::Wrapper(reason)) => {
                write!(f, "the OIP module wrapper is not usable: {reason}")
            }
        }
    }
}

/// Writes `container`, which the compiler built from `program`, as an OIP
/// module and its manifest. `version` is the compiler's version, which the
/// manifest names as its producer.
pub fn write(
    program: &Program,
    container: &Container,
    version: &str,
    options: &OipOptions,
) -> Result<OipOutput, OipError> {
    let listing = list(program, container).map_err(OipError::Listing)?;
    let mut container_bytes = Vec::new();
    container
        .write_to(&mut container_bytes)
        .map_err(|_| OipError::Payload(PayloadError::TooLarge))?;
    let payload = Payload {
        fuel_per_scan: options.fuel_per_scan,
        container: container_bytes.clone(),
        variables: listing
            .variables
            .iter()
            .map(|v| ImageVariable {
                scope: v.scope,
                name: v.name.clone(),
                offset: v.offset,
                encoding: v.encoding,
            })
            .collect(),
    }
    .encode()
    .map_err(OipError::Payload)?;
    let wasm = compose(WRAPPER, &payload).map_err(OipError::Module)?;
    let image_base = regions(WRAPPER).map_err(OipError::Module)?.image;
    let manifest = manifest::write(&ManifestInputs {
        wasm: &wasm,
        container_bytes: &container_bytes,
        container,
        listing: &listing,
        image_base,
        version,
    });
    Ok(OipOutput { wasm, manifest })
}

/// Spec-conformance requirements generated from
/// `specs/design/oip-controller-module.md`. Referenced by
/// `#[spec_test(REQ_OIP_oip_NNN)]`. See `build.rs`.
#[cfg(test)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}
