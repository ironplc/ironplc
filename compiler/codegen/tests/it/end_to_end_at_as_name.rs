//! End-to-end test of a variable named `at` (`--allow-at-as-name`) beside
//! the keyword `AT` of a located variable.

use ironplc_parser::options::CompilerOptions;

use crate::common::assert_run_with;

#[test]
fn end_to_end_when_variable_named_at_then_holds_value() {
    let source = "
FUNCTION F : INT
VAR_INPUT
    at : INT;
END_VAR
    F := at * 2;
END_FUNCTION
PROGRAM main
VAR
    at : INT;
    r : INT;
END_VAR
    at := 7;
    at := at + 1;
    r := F(at := at);
END_PROGRAM";
    assert_run_with::<i32>(
        source,
        &CompilerOptions {
            allow_at_as_name: true,
            ..CompilerOptions::default()
        },
        &[("at", 8), ("r", 16)],
    );
}
