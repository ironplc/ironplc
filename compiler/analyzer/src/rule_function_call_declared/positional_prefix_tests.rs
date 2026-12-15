//! A call that passes its first inputs by position and the rest by name, as
//! CODESYS and TwinCAT allow with `allow_positional_prefix_call`
//! (REQ-CB-analyzer-063 to 067).

use super::*;
use crate::test_helpers::{rule_codes, rule_diagnostics};
use spec_test_macro::spec_test;

/// The options that bind positional inputs before named ones.
fn positional_prefix() -> CompilerOptions {
    CompilerOptions {
        allow_positional_prefix_call: true,
        ..CompilerOptions::default()
    }
}

/// A function with a required input, two inputs with initial values and an
/// output, and a program that calls it with `call`.
fn program(call: &str) -> String {
    format!(
        "
FUNCTION F : INT
VAR_INPUT a : INT; b : INT := 1; c : INT := 2; END_VAR
VAR_OUTPUT q : BOOL; END_VAR
F := a + b + c;
END_FUNCTION
PROGRAM main
VAR r : INT; t : BOOL; END_VAR
{call}
END_PROGRAM"
    )
}

/// The problem codes the rule reports for `call` with `options`.
fn codes(call: &str, options: &CompilerOptions) -> Vec<String> {
    rule_codes(apply, &program(call), options)
}

#[spec_test(REQ_CB_analyzer_063)]
fn apply_when_positional_prefix_allowed_then_ok() {
    for call in [
        "r := F(1, c := 3, q => t);",
        "r := F(1, 2, c := 3);",
        "r := F(q => t, 1, c := 3);",
    ] {
        assert!(codes(call, &positional_prefix()).is_empty(), "{call}");
    }
}

#[spec_test(REQ_CB_analyzer_023)]
fn apply_when_positional_prefix_not_allowed_then_mixed() {
    assert_eq!(
        vec![Problem::FunctionCallMixedArgTypes.code()],
        codes("r := F(1, c := 3);", &CompilerOptions::default())
    );
}

#[spec_test(REQ_CB_analyzer_064)]
fn apply_when_positional_prefix_allowed_and_positional_after_named_then_only_mixed() {
    assert_eq!(
        vec![Problem::FunctionCallMixedArgTypes.code()],
        codes("r := F(c := 3, 1, 2, 3, 4);", &positional_prefix())
    );
}

#[spec_test(REQ_CB_analyzer_066)]
fn apply_when_positional_prefix_more_than_inputs_then_wrong_arg_count() {
    assert_eq!(
        vec![Problem::FunctionCallWrongArgCount.code()],
        codes("r := F(1, 2, 3, 4, q => t, c := 3);", &positional_prefix())
    );
}

#[spec_test(REQ_CB_analyzer_067)]
fn apply_when_mixed_then_help_says_how_to_write_call_in_dialect() {
    let help = |call: &str, options: &CompilerOptions| {
        rule_diagnostics(apply, &program(call), options)[0]
            .help
            .join(" ")
    };
    let without = help("r := F(1, c := 3);", &CompilerOptions::default());
    assert!(
        without.contains("--allow-positional-prefix-call"),
        "{without}"
    );
    let with = help("r := F(c := 3, 1);", &positional_prefix());
    assert!(
        with.contains("positional inputs before the named"),
        "{with}"
    );
}
