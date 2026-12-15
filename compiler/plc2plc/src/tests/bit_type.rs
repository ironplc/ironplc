//! The `BIT` data type (`--allow-bit-type`), round-trip: a structure member
//! and a function block's variable of type `BIT` render as `BIT` and re-parse
//! to the same declarations.

use super::common::*;

#[test]
fn write_to_string_when_bit_members_then_round_trips() {
    let source = "
TYPE Flags :
STRUCT
    ready : BIT;
    busy : BIT;
END_STRUCT;
END_TYPE

FUNCTION_BLOCK FB
VAR_INPUT
    enable : BIT;
END_VAR
VAR
    seen : BIT := TRUE;
END_VAR
    seen := enable;
END_FUNCTION_BLOCK
";
    let options = CompilerOptions {
        allow_bit_type: true,
        ..CompilerOptions::default()
    };
    let rendered = assert_round_trips(source, &options);

    assert!(rendered.contains("ready : BIT"), "{rendered}");
}
