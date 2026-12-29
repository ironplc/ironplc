//! OOP extension: `THIS^` / `SUPER^` round-trip.

use super::common::*;
use rstest::rstest;
use spec_test_macro::spec_test;

fn inheritance_options() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_this_pointer: true,
        ..CompilerOptions::default()
    }
}

/// Each case parses source under `allow_fb_inheritance`, renders it back
/// to text, and re-parses the rendering to confirm it produces the same
/// AST as the original. The caret renders tight against its keyword and
/// against whatever follows it because that is the canonical spelling, not
/// because the parser demands it: `self_ref` always took a gap before the
/// caret, and #1437 widened `symbolic_variable` to take one after. The
/// `self_ref_caret` and `self_ref_chain` rows in
/// `parser/src/tests/whitespace.rs` pin both.
#[rstest]
#[case::this_field_write(
    "
FUNCTION_BLOCK FB_Motor
VAR
    count : INT;
END_VAR
METHOD Run
    THIS^.count := 1;
END_METHOD
END_FUNCTION_BLOCK
"
)]
#[case::super_field_read(
    "
FUNCTION_BLOCK FB_Motor
VAR
    count : INT;
END_VAR
METHOD Run
    count := SUPER^.count;
END_METHOD
END_FUNCTION_BLOCK
"
)]
#[case::this_method_call(
    "
FUNCTION_BLOCK FB_Motor
VAR
    count : INT;
END_VAR
METHOD Start
    count := 1;
END_METHOD
METHOD Run
    THIS^.Start();
END_METHOD
END_FUNCTION_BLOCK
"
)]
#[case::super_method_call_with_args(
    "
FUNCTION_BLOCK FB_Motor
VAR
    count : INT;
END_VAR
METHOD Run
    SUPER^.SetSpeed(rNewSpeed := 1.5);
END_METHOD
END_FUNCTION_BLOCK
"
)]
#[case::base_body_call_in_body(
    "
FUNCTION_BLOCK FB_Motor EXTENDS FB_Base
    SUPER^();
END_FUNCTION_BLOCK
"
)]
#[case::base_body_call_in_method(
    "
FUNCTION_BLOCK FB_Motor EXTENDS FB_Base
METHOD Run
    SUPER^();
END_METHOD
END_FUNCTION_BLOCK
"
)]
// Subscript after `THIS^.field`: every element of the chain renders tight.
#[case::this_field_subscript(
    "
FUNCTION_BLOCK FB_Motor
VAR
    values : ARRAY[0..3] OF INT;
END_VAR
METHOD Run
    THIS^.values[2] := 1;
END_METHOD
END_FUNCTION_BLOCK
"
)]
fn write_to_string_when_self_ref_source_then_round_trips(#[case] source: &'static str) {
    assert_round_trips(source, &inheritance_options());
}

/// Whitespace written between the keyword and its caret is not preserved:
/// the caret belongs to the node, so every spelling renders canonically.
#[test]
fn write_to_string_when_space_before_caret_then_renders_tight() {
    let rendered = assert_round_trips(
        "
FUNCTION_BLOCK FB_Motor
VAR
    count : INT;
END_VAR
METHOD Run
    THIS ^.count := 1;
END_METHOD
END_FUNCTION_BLOCK
",
        &inheritance_options(),
    );
    assert!(
        rendered.contains("THIS^.count"),
        "Expected THIS^.count in output, got: {rendered}"
    );
}

/// REQ-PTR-plc2plc-620
#[spec_test(REQ_PTR_plc2plc_620)]
fn write_to_string_when_this_is_value_then_round_trips() {
    let rendered = assert_round_trips(
        "
FUNCTION_BLOCK FB_Motor
VAR
    same : BOOL;
END_VAR
METHOD Run
    registry[1] := THIS;
    same := registry[1] = THIS;
    THIS^.Take(THIS);
END_METHOD
END_FUNCTION_BLOCK
",
        &inheritance_options(),
    );
    assert!(rendered.contains(":= THIS ;"), "{rendered}");
}
