//! The language server's requirements of `specs/design/variable-history.md`.
//!
//! The language server does not record yet, so each test is ignored, and fails
//! when it is run anyway.

use spec_test_macro::spec_test;

#[spec_test(REQ_VH_cli_001)]
#[ignore = "the language server does not record variables yet"]
fn step_when_several_scans_then_each_recorded_after_initial_values() {
    todo!()
}

#[spec_test(REQ_VH_cli_002)]
#[ignore = "the language server does not record variables yet"]
fn history_requests_when_program_loaded_then_answer_else_error() {
    todo!()
}

#[spec_test(REQ_VH_cli_003)]
#[ignore = "the language server does not record variables yet"]
fn run_when_program_was_running_then_empty_history_with_new_id() {
    todo!()
}

#[spec_test(REQ_VH_cli_004)]
#[ignore = "the language server does not record variables yet"]
fn run_when_successful_then_answer_says_history() {
    todo!()
}

#[spec_test(REQ_VH_cli_005)]
#[ignore = "the language server does not record variables yet"]
fn run_and_step_when_recorded_then_rest_of_answers_unchanged() {
    todo!()
}

#[spec_test(REQ_VH_cli_006)]
#[ignore = "the language server does not record variables yet"]
fn variable_history_when_name_not_listed_then_left_out() {
    todo!()
}
