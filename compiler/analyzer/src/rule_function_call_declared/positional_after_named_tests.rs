//! A call that names its first inputs and passes the rest by position, as
//! TwinCAT allows with `allow_positional_after_named_call`
//! (REQ-CB-analyzer-075 to 078).

use super::*;
use crate::test_helpers::{rule_codes, rule_diagnostics};
use spec_test_macro::spec_test;

/// The options that bind named first inputs before positional ones.
fn positional_after_named() -> CompilerOptions {
    CompilerOptions {
        allow_positional_after_named_call: true,
        ..CompilerOptions::default()
    }
}

/// A function with a required input, two inputs with initial values and an
/// output, and a program that calls it, or the standard `FIND`, with `call`.
fn program(call: &str) -> String {
    format!(
        "
FUNCTION F : INT
VAR_INPUT a : INT; b : INT := 1; c : INT := 2; END_VAR
VAR_OUTPUT q : BOOL; END_VAR
F := a + b + c;
END_FUNCTION
PROGRAM main
VAR r : INT; t : BOOL; s : STRING; END_VAR
{call}
END_PROGRAM"
    )
}

/// The problem codes the rule reports for `call` with `options`.
fn codes(call: &str, options: &CompilerOptions) -> Vec<String> {
    rule_codes(apply, &program(call), options)
}

#[spec_test(REQ_CB_analyzer_075)]
fn apply_when_positional_after_named_allowed_then_ok() {
    for call in [
        "r := F(a := 1, 2, q => t);",
        "r := F(a := 1, b := 2, 3);",
        "r := F(q => t, a := 1, 2, 3);",
        "r := FIND(IN1 := s, '.');",
    ] {
        assert!(codes(call, &positional_after_named()).is_empty(), "{call}");
    }
}

#[spec_test(REQ_CB_analyzer_076)]
fn apply_when_positional_after_named_not_allowed_then_positional_after_named_not_allowed() {
    for options in [
        CompilerOptions::default(),
        CompilerOptions {
            allow_positional_prefix_call: true,
            ..CompilerOptions::default()
        },
    ] {
        assert_eq!(
            vec![Problem::PositionalAfterNamedCallNotAllowed.code()],
            codes("r := FIND(IN1 := s, '.');", &options)
        );
    }
}

#[spec_test(REQ_CB_analyzer_076)]
fn apply_when_positional_after_named_not_allowed_then_help_names_flag() {
    let help = rule_diagnostics(
        apply,
        &program("r := F(a := 1, 2);"),
        &CompilerOptions::default(),
    )[0]
    .help
    .join(" ");
    assert!(
        help.contains("--allow-positional-after-named-call"),
        "{help}"
    );
}

#[spec_test(REQ_CB_analyzer_077)]
fn apply_when_positional_after_named_allowed_and_named_not_first_inputs_then_only_mixed() {
    for call in [
        "r := F(b := 1, 2);",
        "r := F(b := 1, a := 2, 3);",
        "r := F(a := 1, 2, c := 3);",
        "r := FIND(IN2 := '.', s);",
    ] {
        assert_eq!(
            vec![Problem::FunctionCallMixedArgTypes.code()],
            codes(call, &positional_after_named()),
            "{call}"
        );
    }
}

#[spec_test(REQ_CB_analyzer_078)]
fn apply_when_positional_after_named_more_than_inputs_then_wrong_arg_count() {
    assert_eq!(
        vec![Problem::FunctionCallWrongArgCount.code()],
        codes("r := F(a := 1, 2, 3, 4);", &positional_after_named())
    );
}
