//! Round-tripping of a library prefix on a type name (`BROTLib.E_Blink`).
//!
//! The prefix takes no part in AST equality (`BROTLib.E_Blink` names the
//! same type as `E_Blink`), so the round trip alone cannot show that it
//! survives rendering. These tests check the rendered text as well.

use super::common::*;
use spec_test_macro::spec_test;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

#[spec_test(REQ_CL_plc2plc_002)]
fn write_to_string_when_type_names_have_library_prefix_then_prefix_kept() {
    let source = "
FUNCTION_BLOCK FB_Comm EXTENDS BROTLib.FB_EventLog IMPLEMENTS BROTLib.I_Comm
VAR
    blink : BROTLib.E_Blink := BROTLib.E_Blink.slow;
    history : ARRAY[1..2] OF BROTLib.E_Blink;
    timer : BROTLib.FB_Timer(PT := T#1S);
END_VAR
CASE blink OF
    BROTLib.E_Blink.fast: ;
END_CASE;
END_FUNCTION_BLOCK
";
    let rendered = assert_round_trips(source, &twincat());

    for written in [
        "EXTENDS BROTLib.FB_EventLog",
        "IMPLEMENTS BROTLib.I_Comm",
        "blink : BROTLib.E_Blink := BROTLib.E_Blink.slow",
        "OF BROTLib.E_Blink",
        "timer : BROTLib.FB_Timer",
        "BROTLib.E_Blink.fast",
    ] {
        assert!(rendered.contains(written), "{written} in:\n{rendered}");
    }
}
