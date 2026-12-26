//! The JSON manifest OIP reads beside the module
//! (`specs/design/oip-controller-module.md` §4).

use ironplc_container::{Container, TaskType};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::listing::Listing;

/// The name of a task the debug section does not name: the implicit task a
/// program without a configuration runs under (REQ-OIP-oip-011).
pub const DEFAULT_TASK_NAME: &str = "Default";

#[derive(Serialize)]
struct Manifest<'a> {
    oip: u32,
    module: String,
    producer: String,
    source: Source,
    tasks: Vec<Task>,
    variables: Vec<Variable<'a>>,
}

#[derive(Serialize)]
struct Source {
    sha256: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Task {
    name: String,
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    interval_ns: Option<u64>,
    priority: u16,
    programs: Vec<String>,
}

#[derive(Serialize)]
struct Variable<'a> {
    name: &'a str,
    #[serde(rename = "type")]
    ty: &'static str,
    at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    dir: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    length: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    address: Option<&'a str>,
    hold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    constant: bool,
}

/// What the manifest is written from.
pub struct ManifestInputs<'a> {
    /// The module's bytes, which the manifest names by their hash.
    pub wasm: &'a [u8],
    /// The container's bytes, which the manifest names as its source.
    pub container_bytes: &'a [u8],
    pub container: &'a Container,
    pub listing: &'a Listing,
    /// The address of the I/O image in the module's memory.
    pub image_base: u32,
    /// The compiler's version.
    pub version: &'a str,
}

/// The manifest, as pretty-printed JSON.
pub fn write(inputs: &ManifestInputs<'_>) -> String {
    let manifest = Manifest {
        oip: 1,
        module: sha256_hex(inputs.wasm),
        producer: format!("IronPLC {}", inputs.version),
        source: Source {
            sha256: sha256_hex(inputs.container_bytes),
        },
        tasks: tasks(inputs.container, inputs.listing),
        variables: inputs
            .listing
            .variables
            .iter()
            .map(|v| Variable {
                name: &v.manifest_name,
                ty: v.encoding.type_name(),
                at: u64::from(inputs.image_base) + u64::from(v.offset),
                dir: v.dir.map(|d| d.as_str()),
                length: v.encoding.length(),
                unit: v.encoding.unit(),
                size: v.encoding.unit().map(|_| v.encoding.size()),
                address: v.address.as_deref(),
                hold: false,
                constant: v.constant,
            })
            .collect(),
    };
    // Serializing these types cannot fail: every key is a string.
    serde_json::to_string_pretty(&manifest).unwrap_or_default() + "\n"
}

/// One entry per task in the task table, in its order (REQ-OIP-oip-010).
fn tasks(container: &Container, listing: &Listing) -> Vec<Task> {
    let names = container
        .debug_section
        .as_ref()
        .map(|d| d.task_names.as_slice())
        .unwrap_or_default();
    let table = &container.task_table;
    table
        .tasks
        .iter()
        .enumerate()
        .map(|(index, task)| {
            let name = names
                .iter()
                .find(|n| usize::from(n.task_index) == index)
                .map(|n| n.name.clone())
                .unwrap_or_else(|| DEFAULT_TASK_NAME.to_string());
            let (kind, interval_ns) = match task.task_type {
                TaskType::Cyclic => ("periodic", Some(task.interval_us.saturating_mul(1000))),
                _ => ("step", None),
            };
            let programs = table
                .programs
                .iter()
                .enumerate()
                .filter(|(_, p)| p.task_id == task.task_id)
                .filter_map(|(position, _)| listing.instances.get(position).cloned())
                .collect();
            Task {
                name,
                kind,
                interval_ns,
                priority: task.priority,
                programs,
            }
        })
        .collect()
}

/// The lowercase hexadecimal SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
