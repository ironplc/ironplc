//! `REF=` binding a reference to the result of a call (`r REF= f.M();`,
//! `r REF= F();`), as TcUnit's `TEST` and `FB_AdsTestResultLogger` do.

use super::common::*;
use spec_test_macro::spec_test;

fn parse_with_reference_to(source: &str) -> Library {
    let options = CompilerOptions {
        allow_reference_to: true,
        allow_pointer_to: true,
        ..CompilerOptions::default()
    };
    let result = parse_program(source, &FileId::default(), &options);
    assert!(result.is_ok(), "Parse failed: {:?}", result.err());
    result.unwrap()
}

/// REQ-RTO-parser-211: `r REF= f.M(...);` is a reference binding whose value
/// is the method call itself, not `REF()` of it.
#[spec_test(REQ_RTO_parser_211)]
fn parser_spec_req_rto_211_ref_bind_to_method_call_then_value_is_call() {
    let lib = parse_with_reference_to(
        "PROGRAM main
VAR
    r : REFERENCE TO INT;
END_VAR
    r REF= suites[i]^.AddTest(TestName := 'a', IsTestOrdered := FALSE);
END_PROGRAM",
    );
    let assignment = cast!(only_statement(&lib), StmtKind::Assignment);
    assert!(assignment.ref_bind);
    assert_eq!(assignment.target.to_string(), "r");
    let call = cast!(&assignment.value.kind, ExprKind::MethodCall);
    assert_eq!(call.method, Id::from("AddTest"));
    assert_eq!(call.params.len(), 2);
}

/// REQ-RTO-parser-212: `r REF= F(...);` is a reference binding whose value is
/// the function call itself. A function block's own method called by its
/// bare name parses the same way.
#[spec_test(REQ_RTO_parser_212)]
fn parser_spec_req_rto_212_ref_bind_to_function_call_then_value_is_call() {
    let lib = parse_with_reference_to(
        "PROGRAM main
VAR
    r : REFERENCE TO INT;
END_VAR
    r REF= GetTestByName(name);
END_PROGRAM",
    );
    let assignment = cast!(only_statement(&lib), StmtKind::Assignment);
    assert!(assignment.ref_bind);
    let call = cast!(&assignment.value.kind, ExprKind::Function);
    assert_eq!(call.name, Id::from("GetTestByName"));
}

/// Member access on a call's result is not accepted (ironplc/ironplc#2730),
/// so a binding to a field of what a call returns stays a syntax error.
#[test]
fn ref_bind_when_call_result_has_member_access_then_error() {
    let options = CompilerOptions {
        allow_reference_to: true,
        ..CompilerOptions::default()
    };
    let result = parse_program(
        "PROGRAM main
VAR
    r : REFERENCE TO INT;
END_VAR
    r REF= f.M().count;
END_PROGRAM",
        &FileId::default(),
        &options,
    );
    assert_eq!(result.unwrap_err().code, "P0002");
}
