//! A variable-length array parameter (`ARRAY[*] OF INT`) round-trips with
//! one `*` for each dimension. The analyzer gates it, so the parser reads it
//! in every dialect.

use super::common::*;
use spec_test_macro::spec_test;

#[spec_test(REQ_VLA_plc2plc_001)]
fn write_to_string_when_variable_length_arrays_then_round_trips() {
    let source = "
FUNCTION F : DINT
VAR_IN_OUT
    a : ARRAY[*] OF INT;
    b : ARRAY[*,*] OF STRING[10];
    c : ARRAY[*, *, *] OF REF_TO INT;
END_VAR
    F := LOWER_BOUND(a, 1) + UPPER_BOUND(b, 2);
END_FUNCTION
";
    let options = CompilerOptions {
        allow_ref_to: true,
        ..CompilerOptions::default()
    };

    let rendered = assert_round_trips(source, &options);

    for stars in ["[ * ]", "[ *, * ]", "[ *, *, * ]"] {
        assert!(rendered.contains(stars), "{stars} in {rendered}");
    }
}
