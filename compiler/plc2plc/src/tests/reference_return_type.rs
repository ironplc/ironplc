//! `REFERENCE TO` and `POINTER TO` spelled in place as the return type of a
//! function, method, interface method or property round-trip. The AST
//! records which keyword spelled each, so the re-parse proves it is kept.

use super::common::*;
use spec_test_macro::spec_test;

/// REQ-RTO-plc2plc-603: reference and pointer return types keep their keyword.
#[spec_test(REQ_RTO_plc2plc_603)]
fn plc2plc_spec_req_rto_603_reference_return_types_then_round_trip() {
    let source = "
TYPE
    ST_Results : STRUCT
        count : INT;
    END_STRUCT;
END_TYPE

INTERFACE I_Results
METHOD GetResults : REFERENCE TO ST_Results
END_METHOD
END_INTERFACE

FUNCTION F : POINTER TO POINTER TO INT
    F := F;
END_FUNCTION

FUNCTION_BLOCK FB_Results IMPLEMENTS I_Results
VAR
    results : ST_Results;
END_VAR
METHOD GetResults : REFERENCE TO ST_Results
    GetResults REF= results;
END_METHOD
PROPERTY Count : POINTER TO INT
GET
    Count := Count;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK
";
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        allow_reference_to: true,
        allow_pointer_to: true,
        ..CompilerOptions::default()
    };

    assert_round_trips(source, &options);
}
