//! `UNION ... END_UNION` type declarations (`--allow-union`) round-trip,
//! including a union used as a structure field and an array element.

use super::common::*;
use spec_test_macro::spec_test;

const SOURCE: &str = "
TYPE
    U_Value :
    UNION
        i : INT;
        r : REAL;
        b : ARRAY[0..3] OF BYTE;
    END_UNION;
    S_Holder :
    STRUCT
        value : U_Value;
        values : ARRAY[0..1] OF U_Value;
    END_STRUCT;
END_TYPE
";

#[spec_test(REQ_UN_plc2plc_001)]
#[test]
fn write_to_string_when_union_then_round_trips() {
    let options = CompilerOptions {
        allow_union: true,
        ..CompilerOptions::default()
    };

    assert_round_trips(SOURCE, &options);
}
