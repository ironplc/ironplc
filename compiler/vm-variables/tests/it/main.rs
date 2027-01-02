//! Single integration-test binary for `ironplc-vm-variables`: programs
//! compiled from source, run in the VM, and read and written through the API.
//!
//! Wired up as a single test target via `[[test]]` in `vm-variables/Cargo.toml`
//! so that `main.rs` is the crate root and `mod foo;` resolves to `it/foo.rs`.

mod common;

/// Spec-conformance requirements generated from
/// `specs/design/vm-variable-access.md` and `specs/design/variable-history.md`.
/// Referenced by `#[spec_test(REQ_VA_vm_variables_NNN)]` and
/// `#[spec_test(REQ_VH_vm_variables_NNN)]`. See `vm-variables/build.rs`.
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}

/// Meta-test: every requirement this crate has in those documents has a
/// `#[spec_test(...)]` somewhere in this crate's `src/` or `tests/`.
#[test]
fn all_spec_requirements_have_tests() {
    assert!(
        spec_requirements::UNTESTED.is_empty(),
        "Requirements in spec with no conformance test: {:?}",
        spec_requirements::UNTESTED
    );
}

mod calendar;
mod chart_number;
mod enumerations;
mod errors;
mod finding;
mod functions;
mod history;
mod history_model;
mod instances;
mod listing;
mod read_only;
mod reading;
mod string_history;
mod values;
mod writing;
