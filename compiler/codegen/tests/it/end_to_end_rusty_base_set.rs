//! End-to-end tests for what the `rusty` base set declares its own way.

use ironplc_parser::options::{CompilerOptions, Profile};

use crate::common::assert_run_with;

/// Under the `rusty` profile, `TRUNC` of a `REAL` and of
/// an `LREAL` is a `DINT` with the fraction cut off.
#[spec_test_macro::spec_test(REQ_BSD_codegen_005)]
fn end_to_end_when_rusty_trunc_then_fraction_cut_off() {
    assert_run_with(
        "PROGRAM main VAR a, b : DINT; r : REAL := 2.7; l : LREAL := -2.7; END_VAR \
         a := TRUNC(r); b := TRUNC(l); END_PROGRAM",
        &CompilerOptions::from_profile(Profile::Rusty),
        &[("a", 2), ("b", -2)],
    );
}
