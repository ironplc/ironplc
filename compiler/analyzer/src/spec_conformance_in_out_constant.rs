//! Spec conformance tests for the `VAR_IN_OUT CONSTANT` parameter
//! (`--allow-in-out-constant`) in the write rules of
//! `specs/design/constant-variable-inference.md`.

use ironplc_dsl::common::{DeclarationQualifier, Library};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_parser::parse_program;
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::stages::analyze;
use crate::test_helpers::declaration_qualifiers;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_in_out_constant: true,
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    }
}

fn analyze_codes(program: &str) -> (Library, Vec<String>) {
    let options = options();
    let library = parse_program(program, &FileId::default(), &options).unwrap();
    let (library, context) = analyze(&[&library], &options).unwrap();
    let codes = context
        .diagnostics()
        .iter()
        .map(|d| d.code.clone())
        .collect();
    (library, codes)
}

/// REQ-CVI-analyzer-022: An argument bound to a `VAR_IN_OUT CONSTANT`
/// parameter of a function, function block or method is not a write, so the
/// variable is still inferred constant.
#[rstest]
#[case::function("y := Show(v := x);")]
#[case::function_block("s(v := x); y := s.q;")]
#[case::method("y := s.M(w := x);")]
#[spec_test(REQ_CVI_analyzer_022)]
fn analyzer_spec_req_cvi_022_in_out_constant_argument_is_not_a_write(#[case] body: &str) {
    let program = format!(
        "
FUNCTION Show : INT
VAR_IN_OUT CONSTANT
    v : INT;
END_VAR
    Show := v;
END_FUNCTION

FUNCTION_BLOCK Shower
VAR_IN_OUT CONSTANT
    v : INT;
END_VAR
VAR_OUTPUT
    q : INT;
END_VAR
METHOD M : INT
VAR_IN_OUT CONSTANT
    w : INT;
END_VAR
    M := w;
END_METHOD
    q := v;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    x : INT := 5;
    y : INT;
    s : Shower;
END_VAR
    {body}
END_PROGRAM"
    );
    let (library, codes) = analyze_codes(&program);

    assert!(codes.is_empty(), "codes {codes:?}");
    assert_eq!(
        vec![DeclarationQualifier::Constant],
        declaration_qualifiers(&library, "x")
    );
}

/// REQ-CVI-analyzer-055: Calling an instance a `VAR_IN_OUT CONSTANT`
/// parameter holds is P4064 when the call passes it an argument, and not
/// when it passes none.
#[rstest]
#[case::no_argument("c();", false)]
#[case::input("c(step := 1);", true)]
#[spec_test(REQ_CVI_analyzer_055)]
fn analyzer_spec_req_cvi_055_call_with_argument_writes_in_out_constant_instance(
    #[case] call: &str,
    #[case] is_p4064: bool,
) {
    let program = format!(
        "
FUNCTION_BLOCK Counter
VAR_INPUT
    step : INT;
END_VAR
VAR_OUTPUT
    count : INT;
END_VAR
    count := count + step;
END_FUNCTION_BLOCK

FUNCTION_BLOCK User
VAR_IN_OUT CONSTANT
    c : Counter;
END_VAR
VAR_OUTPUT
    n : INT;
END_VAR
    {call}
    n := c.count;
END_FUNCTION_BLOCK"
    );
    let (_, codes) = analyze_codes(&program);

    assert_eq!(
        is_p4064,
        codes.contains(&"P4064".to_string()),
        "codes {codes:?}"
    );
}
