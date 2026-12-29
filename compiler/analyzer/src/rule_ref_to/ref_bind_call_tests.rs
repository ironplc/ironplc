//! Tests for `REF=` binding a reference to the result of a call
//! (`r REF= fb.M()`, `r REF= F()`): the call must return a reference
//! (P2051), to the type the bound reference refers to (P2032).

use crate::test_helpers::rule_codes;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

/// A function block whose methods return a reference to an `INT`, a
/// reference to a `REAL` and an `INT`, a function returning an `INT`, and a
/// program that binds `r : REFERENCE TO INT` or `rw : REFERENCE TO DWORD`
/// with `body`.
fn program(body: &str) -> String {
    format!(
        "TYPE RINT : REFERENCE TO INT; END_TYPE
TYPE RREAL : REFERENCE TO REAL; END_TYPE
FUNCTION_BLOCK FB_Source
VAR
    count : INT;
    level : REAL;
END_VAR
METHOD GetCount : RINT
    GetCount REF= count;
END_METHOD
METHOD GetLevel : RREAL
    GetLevel REF= level;
END_METHOD
METHOD Number : INT
    Number := 1;
END_METHOD
METHOD Again : RINT
    Again REF= GetCount();
END_METHOD
END_FUNCTION_BLOCK
FUNCTION One : INT
    One := 1;
END_FUNCTION
PROGRAM Main
VAR
    source : FB_Source;
    r : REFERENCE TO INT;
    rw : REFERENCE TO DWORD;
END_VAR
    {body}
END_PROGRAM"
    )
}

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

#[test]
fn apply_when_ref_bind_to_method_returning_same_reference_then_ok() {
    let codes = rule_codes(
        super::apply,
        &program("r REF= source.GetCount();"),
        &twincat(),
    );
    assert!(codes.is_empty(), "{codes:?}");
}

/// REQ-RTO-analyzer-320: a call whose result is not a reference cannot be
/// bound with `REF=`, whether a method or a function.
#[spec_test(REQ_RTO_analyzer_320)]
fn analyzer_spec_req_rto_320_ref_bind_to_call_not_returning_reference_then_p2051() {
    let codes = rule_codes(
        super::apply,
        &program("r REF= source.Number();\n    r REF= One();"),
        &twincat(),
    );
    assert_eq!(
        codes,
        vec![
            Problem::RefBindCallNotReference.code(),
            Problem::RefBindCallNotReference.code()
        ]
    );
}

/// REQ-RTO-analyzer-321: a call returning a reference to another type is a
/// reference type mismatch, unless type punning is allowed and the two
/// types are held the same way, as a `REAL` and a `DWORD` are.
#[spec_test(REQ_RTO_analyzer_321)]
fn analyzer_spec_req_rto_321_ref_bind_to_call_returning_other_reference_then_p2032() {
    let held_differently = program("r REF= source.GetLevel();");
    let held_the_same_way = program("rw REF= source.GetLevel();");
    let mismatch = vec![Problem::ReferenceTypeMismatch.code()];
    assert_eq!(
        rule_codes(super::apply, &held_differently, &twincat()),
        mismatch
    );
    assert_eq!(
        rule_codes(super::apply, &held_the_same_way, &twincat()),
        mismatch
    );
    let punning = CompilerOptions {
        allow_ref_type_punning: true,
        ..twincat()
    };
    assert_eq!(
        rule_codes(super::apply, &held_differently, &punning),
        mismatch
    );
    assert!(rule_codes(super::apply, &held_the_same_way, &punning).is_empty());
}
