//! The debug server's requirements of `specs/design/variable-history.md`.
//!
//! The debug server does not record yet, so each test is ignored, and fails
//! when it is run anyway.

use spec_test_macro::spec_test;

/// Spec-conformance requirements generated from the design documents this
/// crate owns requirements in. See vm-cli/build.rs.
#[allow(dead_code)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}

#[spec_test(REQ_VH_vm_cli_001)]
#[ignore = "the debug server does not record variables yet"]
fn run_when_scans_complete_then_each_recorded_after_initial_values() {
    todo!()
}

#[spec_test(REQ_VH_vm_cli_002)]
#[ignore = "the debug server does not record variables yet"]
fn run_when_scan_interrupted_then_recorded_once_when_it_completes() {
    todo!()
}

#[spec_test(REQ_VH_vm_cli_003)]
#[ignore = "the debug server does not record variables yet"]
fn history_requests_when_stopped_then_answer_else_refused() {
    todo!()
}

#[spec_test(REQ_VH_vm_cli_004)]
#[ignore = "the debug server does not record variables yet"]
fn variable_history_when_stopped_within_scan_then_value_at_stop() {
    todo!()
}

#[spec_test(REQ_VH_vm_cli_005)]
#[ignore = "the debug server does not record variables yet"]
fn history_requests_when_same_session_then_same_id() {
    todo!()
}

#[spec_test(REQ_VH_vm_cli_006)]
#[ignore = "the debug server does not record variables yet"]
fn variable_history_when_name_not_listed_then_left_out() {
    todo!()
}
