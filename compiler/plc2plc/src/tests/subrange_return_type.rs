//! A subrange spelled in place as the return type of a function, method or
//! property (`--allow-subrange-return-type`, `FUNCTION F : UINT(0..10)`)
//! round-trips. The flag gates the form in the analyzer, so the parser reads
//! it with or without the flag.

use super::common::*;

#[test]
fn write_to_string_when_subrange_return_types_then_round_trips() {
    let source = "
FUNCTION F : UINT(0..10)
    F := 1;
END_FUNCTION

FUNCTION G : DINT(-10..-2)
    G := -3;
END_FUNCTION

FUNCTION_BLOCK FB_A
VAR
    n : UINT(0..10);
END_VAR
METHOD GetN : UINT(0..10)
    GetN := n;
END_METHOD
PROPERTY Level : INT(1..5)
GET
    Level := 1;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK
";
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };

    let rendered = assert_round_trips(source, &options);

    assert!(
        rendered.contains("FUNCTION F : UINT ( 0.. 10 )"),
        "{rendered}"
    );
    assert!(
        rendered.contains("METHOD GetN : UINT ( 0.. 10 )"),
        "{rendered}"
    );
}

#[test]
fn write_to_string_when_subrange_return_type_has_constant_bound_then_round_trips() {
    let source = "
FUNCTION F : UINT(0..MaxN)
    F := 1;
END_FUNCTION
";

    let rendered = assert_round_trips(source, &CompilerOptions::default());

    assert!(rendered.contains("MaxN"), "{rendered}");
}
