//! OOP extension: a method call whose receiver follows fields, subscripts
//! and dereferences, round-trip. The renderer writes the receiver as the
//! variable reference it is.

use super::common::*;
use rstest::rstest;

#[rstest]
#[case::nested_field("axis.drive.Start();")]
#[case::pointer("p^.Start();")]
#[case::array_element("motors[i].Start(speed := 1);")]
#[case::element_of_pointers("ps[i + 1]^.Start(speed := 1);")]
#[case::chained("ps[i]^.drive.Start();")]
#[case::self_ref_field("THIS^.axis.Start();")]
#[case::assigned("v := p^.Rate();")]
#[case::binary_operand("v := ps[i]^.Rate() + 1;")]
#[case::if_condition("IF p^.IsFast() THEN v := 1; END_IF;")]
#[case::for_bound("FOR i := 1 TO p^.Count() BY 1 DO v := i; END_FOR;")]
fn write_to_string_when_method_call_on_receiver_variable_then_round_trips(#[case] body: &str) {
    let source = format!(
        "
FUNCTION_BLOCK FB_Axis
VAR
    axis : FB_Axis;
    motors : ARRAY[1..2] OF FB_Motor;
    p : POINTER TO FB_Motor;
    ps : ARRAY[1..2] OF POINTER TO FB_Motor;
    i : INT;
    v : INT;
END_VAR
{body}
END_FUNCTION_BLOCK
"
    );
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        allow_this_pointer: true,
        allow_pointer_to: true,
        ..CompilerOptions::default()
    };
    assert_round_trips(&source, &options);
}
