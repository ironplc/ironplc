//! A call of the function block instance a pointer refers to (`p^(...)`)
//! renders the dereferenced variable reference before the argument list,
//! and the rendering re-parses to the same call.

use super::common::*;

/// `G` is not declared: it stands for a global variable list, as
/// `GVL_TcUnit.CurrentTestSuiteBeingCalled^()` in TcUnit, and the round trip
/// does not resolve names.
#[test]
fn write_to_string_when_called_through_dereference_then_round_trips() {
    assert_round_trips(
        "
FUNCTION_BLOCK CNT
VAR_INPUT
    IN : BOOL;
END_VAR
VAR_OUTPUT
    Q : BOOL;
END_VAR
    Q := IN;
END_FUNCTION_BLOCK
PROGRAM main
VAR
    p : POINTER TO CNT;
    pp : POINTER TO POINTER TO CNT;
    q : BOOL;
END_VAR
    p^();
    G.p^(IN := TRUE);
    pp^^(IN := FALSE, Q => q);
END_PROGRAM
",
        &CompilerOptions::from_dialect(Dialect::TwinCat),
    );
}
