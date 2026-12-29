//! Spec conformance tests for `THIS` used as a value (analyzer-owned
//! requirements): its type, and where it is allowed.
//!
//! See `specs/design/adr-and-pointer-to.md`.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::stages::analyze;

/// Two blocks, one derived from the other, pointers to each, and `body` in a
/// method of the base.
fn suite(body: &str) -> String {
    format!(
        "VAR_GLOBAL
    suites : ARRAY[1..4] OF POINTER TO FB_Suite;
    suite : POINTER TO FB_Suite;
    other : POINTER TO FB_Other;
END_VAR
FUNCTION F_Take : INT
VAR_INPUT
    p : POINTER TO FB_Suite;
END_VAR
    F_Take := 1;
END_FUNCTION
FUNCTION_BLOCK FB_Other
VAR
    k : INT;
END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_Suite
VAR
    n : INT;
    same : BOOL;
END_VAR
METHOD Register
{body}
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_Derived EXTENDS FB_Suite
END_FUNCTION_BLOCK"
    )
}

/// The problem codes `source` has in the `twincat` dialect.
fn codes(source: &str) -> Vec<String> {
    codes_in(Dialect::TwinCat, source)
}

/// The problem codes `source` has in `dialect`.
fn codes_in(dialect: Dialect, source: &str) -> Vec<String> {
    let options = CompilerOptions::from_dialect(dialect);
    let library = parse_program(source, &FileId::default(), &options).unwrap();
    let (_library, context) = analyze(&[&library], &options).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|d| d.code.clone())
        .collect()
}

/// REQ-PTR-analyzer-430
#[spec_test(REQ_PTR_analyzer_430)]
fn analyze_when_this_used_as_pointer_to_enclosing_block_then_ok() {
    for body in [
        "suite := THIS;",
        "suites[n] := THIS;",
        "same := suite = THIS;",
        "same := THIS <> suite;",
        "n := F_Take(THIS);",
        "suite := (THIS);",
    ] {
        assert_eq!(codes(&suite(body)), Vec::<String>::new(), "{body}");
    }
}

/// REQ-PTR-analyzer-430: the block's own body and a property accessor, as
/// well as a method.
#[rstest]
#[case::body("same := suite = THIS;")]
#[case::accessor("PROPERTY Own : BOOL GET Own := suite = THIS; END_GET END_PROPERTY")]
fn analyze_when_this_in_body_or_accessor_then_ok(#[case] member: &str) {
    let source = format!(
        "VAR_GLOBAL suite : POINTER TO FB_Suite; END_VAR
FUNCTION_BLOCK FB_Suite
VAR same : BOOL; END_VAR
{member}
END_FUNCTION_BLOCK"
    );
    assert_eq!(codes(&source), Vec::<String>::new());
}

/// REQ-PTR-analyzer-434
#[spec_test(REQ_PTR_analyzer_434)]
fn analyze_when_this_is_value_in_rusty_dialect_then_ok() {
    let source = "FUNCTION_BLOCK FB_Suite
VAR own : REF_TO FB_Suite; END_VAR
own := THIS;
END_FUNCTION_BLOCK";
    assert_eq!(codes_in(Dialect::Rusty, source), Vec::<String>::new());
}

/// REQ-PTR-analyzer-431
#[spec_test(REQ_PTR_analyzer_431)]
#[rstest]
#[case::without_type_punning(Dialect::TwinCat)]
#[case::with_type_punning(Dialect::Codesys)]
fn analyze_when_this_assigned_to_another_type_then_p2032(#[case] dialect: Dialect) {
    for body in ["other := THIS;", "n := THIS;", "same := THIS;"] {
        assert_eq!(codes_in(dialect, &suite(body)), ["P2032"], "{body}");
    }
}

/// REQ-PTR-analyzer-432
#[spec_test(REQ_PTR_analyzer_432)]
fn analyze_when_this_outside_function_block_then_p4074() {
    let source = format!(
        "{}\nPROGRAM main\nVAR p : POINTER TO FB_Suite; END_VAR\np := THIS;\nEND_PROGRAM",
        suite("n := 1;")
    );
    assert_eq!(codes(&source), ["P4074"]);
}

/// REQ-PTR-analyzer-433
#[spec_test(REQ_PTR_analyzer_433)]
fn analyze_when_this_is_operand_of_arithmetic_or_adr_then_error() {
    assert_eq!(codes(&suite("n := THIS + 1;")), ["P2033"]);
    assert_eq!(codes(&suite("suite := ADR(THIS);")), ["P2028"]);
}
