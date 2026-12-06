//! METHOD and PROPERTY declarations in a PROGRAM (`--allow-program-methods`),
//! round-trip. Members render between the program's variable blocks and its
//! body, as in a function block.

use super::common::*;
use rstest::rstest;

#[rstest]
#[case::method_and_program_body(
    "
PROGRAM main
VAR
    nTotal : INT;
END_VAR
METHOD Add : INT
VAR_INPUT
    a : INT;
    b : INT;
END_VAR
    Add := a + b;
END_METHOD
    nTotal := nTotal + 1;
END_PROGRAM
"
)]
#[case::property_and_method(
    "
PROGRAM main
VAR
    nValue : INT;
END_VAR
METHOD Reset
    nValue := 0;
END_METHOD
PROPERTY Value : INT
GET
    Value := nValue;
END_GET
SET
    nValue := Value;
END_SET
END_PROPERTY
END_PROGRAM
"
)]
fn write_to_string_when_program_member_source_then_round_trips(#[case] source: &'static str) {
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        allow_program_methods: true,
        ..CompilerOptions::default()
    };
    assert_round_trips(source, &options);
}
