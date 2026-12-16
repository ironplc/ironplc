//! Tests of lowering a body that names a `VAR_STAT` variable.

use crate::test_support::lower;

// A `VAR_STAT` is not lowered yet. A statement that names one is
// unsupported, rather than working on a local that starts again on every
// call, or on a field that each instance holds.

#[test]
fn lower_statement_when_function_var_stat_then_unsupported() {
    let outcome = lower(
        "FUNCTION F : DINT VAR_STAT n : DINT; END_VAR n := n + 1; END_FUNCTION",
        "F",
    );
    assert_eq!(outcome.statements, ["unsupported"]);
}

#[test]
fn lower_statement_when_function_block_var_stat_then_unsupported() {
    let outcome = lower(
        "FUNCTION_BLOCK FB VAR_STAT n : DINT; END_VAR n := n + 1; END_FUNCTION_BLOCK",
        "FB",
    );
    assert_eq!(outcome.statements, ["unsupported"]);
}

#[test]
fn lower_statement_when_method_var_stat_then_unsupported() {
    let outcome = lower(
        "FUNCTION_BLOCK FB
         METHOD M VAR_STAT n : DINT; END_VAR
           n := n + 1;
         END_METHOD
         END_FUNCTION_BLOCK",
        "FB.M",
    );
    assert_eq!(outcome.statements, ["unsupported"]);
}
