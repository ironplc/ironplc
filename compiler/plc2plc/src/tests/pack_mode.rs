//! `{attribute 'pack_mode'}` above a structure (`--allow-pragmas`)
//! round-trips, as it changes the structure's size.

use super::common::*;
use spec_test_macro::spec_test;

const SOURCE: &str = "
{attribute 'pack_mode' := '1'}
TYPE
    Packed :
    STRUCT
        a : BYTE;
        b : DINT;
    END_STRUCT;
END_TYPE
TYPE
    Padded :
    STRUCT
        a : BYTE;
        b : DINT;
    END_STRUCT;
END_TYPE
";

/// REQ-PTR-plc2plc-611
#[spec_test(REQ_PTR_plc2plc_611)]
fn write_to_string_when_pack_mode_then_round_trips() {
    let options = CompilerOptions {
        allow_pragmas: true,
        ..CompilerOptions::default()
    };

    assert_round_trips(SOURCE, &options);
}
