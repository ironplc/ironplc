//! Builds the OIP controller module wrapper (`ironplc-oip-module`) for
//! `wasm32-unknown-unknown` and leaves it in `OUT_DIR` for `include_bytes!`,
//! so the wrapper and the compiler always come from the same build
//! (`specs/design/oip-controller-module.md`, ADR-0080).

use std::env;
use std::path::PathBuf;
use std::process::Command;

/// The module's memory: 64 MiB, initial size equal to maximum, so it never
/// grows (REQ-OIP-oip-033).
const MEMORY_BYTES: u64 = 64 << 20;

/// The crates whose sources make up the wrapper.
const WRAPPER_CRATES: &[&str] = &[
    "oip-module",
    "vm",
    "vm-variables",
    "container",
    "container_derive",
];

fn main() {
    // This crate owns the `REQ-OIP-oip-*` requirements: the manifest, and the
    // module it composes.
    ironplc_spec_requirements_gen::generate(&["oip-controller-module.md"]);

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let workspace = manifest_dir
        .parent()
        .expect("the crate is in the workspace");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("set by cargo"));
    let target_dir = out_dir.join("wrapper-target");

    for krate in WRAPPER_CRATES {
        println!("cargo:rerun-if-changed={}", workspace.join(krate).display());
    }
    println!(
        "cargo:rerun-if-changed={}",
        workspace.join("Cargo.lock").display()
    );

    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut command = Command::new(cargo);
    command
        .current_dir(workspace)
        .args([
            "build",
            "--package",
            "ironplc-oip-module",
            "--lib",
            "--release",
            "--locked",
            "--target",
            "wasm32-unknown-unknown",
        ])
        .env("CARGO_TARGET_DIR", &target_dir)
        // The outer build's flags (coverage instrumentation, wrappers) are
        // for the host; the wrapper gets only its own.
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_BUILD_RUSTFLAGS")
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("CARGO_LLVM_COV")
        .env_remove("CARGO_LLVM_COV_TARGET_DIR")
        .env_remove("LLVM_PROFILE_FILE")
        .env(
            "CARGO_ENCODED_RUSTFLAGS",
            format!(
                "-Clink-arg=--initial-memory={MEMORY_BYTES}\u{1f}-Clink-arg=--max-memory={MEMORY_BYTES}"
            ),
        );
    for (key, _) in env::vars() {
        if key.starts_with("CARGO_TARGET_") && key.ends_with("_RUSTFLAGS") {
            command.env_remove(key);
        }
    }

    let status = command
        .status()
        .expect("cargo runs to build the OIP controller module wrapper");
    assert!(
        status.success(),
        "building the OIP controller module wrapper failed; is the \
         wasm32-unknown-unknown target installed (rust-toolchain.toml names it)?"
    );

    let built = target_dir
        .join("wasm32-unknown-unknown")
        .join("release")
        .join("ironplc_oip_module.wasm");
    std::fs::copy(&built, out_dir.join("wrapper.wasm")).expect("the wrapper was built");
}
