//! `REF=` binding a reference to the result of a function or method call
//! round-trips: the call renders back after `REF=`, not as `REF()` of it.

use super::common::*;
use spec_test_macro::spec_test;

/// REQ-RTO-plc2plc-604: a `REF=` binding to a call renders back as `REF=`
/// followed by the call.
#[spec_test(REQ_RTO_plc2plc_604)]
fn plc2plc_spec_req_rto_604_ref_bind_to_call_then_round_trips() {
    let source = "
PROGRAM main
VAR
    r : REFERENCE TO INT;
    suites : ARRAY[1..2] OF POINTER TO FB_Suite;
    i : INT;
END_VAR
    r REF= results.GetCount();
    r REF= suites[i]^.AddTest(TestName := 'a', IsTestOrdered := FALSE);
    r REF= Select(target := i);
END_PROGRAM
";
    let options = CompilerOptions {
        allow_reference_to: true,
        allow_pointer_to: true,
        ..CompilerOptions::default()
    };

    assert_round_trips(source, &options);
}
