//! Tests of lowering a body that names a `VAR_STAT` variable.
//!
//! Each test that checks a requirement of `specs/design/lowered-program.md`
//! names it.

use ironplc_ir::lowered::{Owner, Section};

use crate::test_support::{lower, lower_bodies, Outcome};

/// The name, owner and section of each variable `outcome` holds.
fn variables(outcome: &Outcome) -> Vec<(String, Owner, Section)> {
    outcome
        .variables
        .iter()
        .map(|variable| {
            (
                variable.name().to_string(),
                variable.owner(),
                variable.section(),
            )
        })
        .collect()
}

/// REQ-LOW-lowering-227: a function's `VAR_STAT` is a global, named for its
/// function.
#[test]
fn lower_statement_when_function_var_stat_then_global_of_its_own() {
    let outcome = lower(
        "FUNCTION F : DINT VAR_STAT n : DINT; END_VAR n := n + 1; END_FUNCTION",
        "F",
    );
    assert_eq!(
        outcome.statements,
        ["assign v0 (add i32s (read i32s v0) (const i32s 1))"]
    );
    assert_eq!(
        variables(&outcome)[0],
        ("F.n".to_string(), Owner::Global, Section::Global)
    );
}

/// REQ-LOW-lowering-227: a block's `VAR_STAT` is no field of its instance,
/// so the block's body and its method reach the same global, not `this^`.
#[test]
fn lower_statement_when_block_and_method_name_var_stat_then_same_global() {
    let outcome = lower_bodies(
        "FUNCTION_BLOCK FB
         VAR_STAT n : DINT; END_VAR
         METHOD M n := n + 2; END_METHOD
         n := n + 1;
         END_FUNCTION_BLOCK",
        &["FB", "FB.M"],
    );
    let statics: Vec<_> = variables(&outcome)
        .into_iter()
        .filter(|(_, owner, _)| *owner == Owner::Global)
        .collect();
    assert_eq!(
        statics,
        [("FB.n".to_string(), Owner::Global, Section::Global)]
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v1 (add i32s (read i32s v1) (const i32s 1))",
            "assign v1 (add i32s (read i32s v1) (const i32s 2))",
        ]
    );
}

/// REQ-LOW-lowering-227: a method's `VAR_STAT` is a global, named for its
/// block and method.
#[test]
fn lower_statement_when_method_var_stat_then_global_named_for_method() {
    let outcome = lower(
        "FUNCTION_BLOCK FB
         METHOD M VAR_STAT n : DINT; END_VAR
           n := n + 1;
         END_METHOD
         END_FUNCTION_BLOCK",
        "FB.M",
    );
    let statics: Vec<_> = variables(&outcome)
        .into_iter()
        .filter(|(_, owner, _)| *owner == Owner::Global)
        .collect();
    assert_eq!(
        statics,
        [("FB.M.n".to_string(), Owner::Global, Section::Global)]
    );
}
