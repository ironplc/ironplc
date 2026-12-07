//! Round trip of a method's `VAR_INST` section.

use super::common::*;

#[test]
fn write_to_string_when_method_has_var_inst_then_round_trips() {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    assert_round_trips(
        "FUNCTION_BLOCK FB
METHOD Advance : INT
VAR_INST
    nStage : INT := 5;
    t : TON;
END_VAR
nStage := nStage + 1;
Advance := nStage;
END_METHOD
END_FUNCTION_BLOCK",
        &options,
    );
}
