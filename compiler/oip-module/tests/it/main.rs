//! Single integration-test binary for `ironplc-oip-module`: programs
//! compiled from source and run through the controller, on the host.

mod common;

/// Spec-conformance requirements generated from
/// `specs/design/oip-controller-module.md`. Referenced by
/// `#[spec_test(REQ_OIP_oip_module_NNN)]`. See `oip-module/build.rs`.
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}

/// Meta-test: every `REQ-OIP-oip-module-NNN` requirement has a
/// `#[spec_test(...)]` somewhere in this crate's `src/` or `tests/`.
#[test]
fn all_spec_requirements_have_tests() {
    assert!(
        spec_requirements::UNTESTED.is_empty(),
        "Requirements in spec with no conformance test: {:?}",
        spec_requirements::UNTESTED
    );
}

mod controller;
