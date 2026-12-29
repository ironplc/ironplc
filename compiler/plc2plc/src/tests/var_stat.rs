//! Round trip of a `VAR_STAT` section.

use super::common::*;

#[test]
fn write_to_string_when_function_and_block_have_var_stat_then_round_trips() {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    assert_round_trips(
        "FUNCTION Counter : INT
VAR_STAT
    count : INT := 5;
END_VAR
count := count + 1;
Counter := count;
END_FUNCTION
FUNCTION_BLOCK FB
VAR_STAT
    shared : INT;
END_VAR
METHOD Advance : INT
VAR_STAT
    calls : UINT := 0;
END_VAR
calls := calls + 1;
END_METHOD
shared := shared + 1;
END_FUNCTION_BLOCK",
        &options,
    );
}
