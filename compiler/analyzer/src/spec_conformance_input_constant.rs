//! Spec conformance tests for the `VAR_INPUT CONSTANT` input
//! (`--allow-input-constant`), "Constant inputs" in
//! `specs/design/constant-variable-inference.md`.

use ironplc_dsl::core::{FileId, Id};
use ironplc_parser::options::CompilerOptions;
use ironplc_parser::parse_program;
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::semantic_context::SemanticContext;
use crate::stages::analyze;
use crate::symbol_environment::{ScopeKind, ScopePath};

fn analyzed(program: &str) -> (SemanticContext, Vec<String>) {
    let options = CompilerOptions {
        allow_input_constant: true,
        allow_constant_type_params: true,
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };
    let library = parse_program(program, &FileId::default(), &options).unwrap();
    let (_, context) = analyze(&[&library], &options).unwrap();
    let codes = context
        .diagnostics()
        .iter()
        .map(|d| d.code.clone())
        .collect();
    (context, codes)
}

/// A block with the input `k` and body `block_body`, a block that extends it,
/// and a program that declares `instance` and whose body is `program_body`.
fn program(block_body: &str, instance: &str, program_body: &str) -> String {
    format!(
        "
FUNCTION_BLOCK Gain
VAR_INPUT CONSTANT
    k : INT := 2;
END_VAR
VAR_OUTPUT
    q : INT;
END_VAR
    {block_body}
END_FUNCTION_BLOCK

FUNCTION_BLOCK Fine EXTENDS Gain
END_FUNCTION_BLOCK

PROGRAM main
VAR
    inst : {instance};
END_VAR
    {program_body}
END_PROGRAM"
    )
}

/// REQ-CVI-analyzer-056: An instance initializer may set the input, of the
/// block or of one it extends.
#[rstest]
#[case::own("Gain := (k := 3)")]
#[case::inherited("Fine := (k := 3)")]
#[spec_test(REQ_CVI_analyzer_056)]
fn analyzer_spec_req_cvi_056_instance_initializer_sets_input_constant(#[case] instance: &str) {
    let (_, codes) = analyzed(&program("q := k;", instance, "inst();"));

    assert!(codes.is_empty(), "codes {codes:?}");
}

/// REQ-CVI-analyzer-057: An assignment to the input is P4064, in its POU and
/// through an instance.
#[rstest]
#[case::in_its_block("k := 3;", "inst();")]
#[case::through_an_instance("q := k;", "inst.k := 3;")]
#[spec_test(REQ_CVI_analyzer_057)]
fn analyzer_spec_req_cvi_057_input_constant_assignment_is_p4064(
    #[case] block_body: &str,
    #[case] program_body: &str,
) {
    let (_, codes) = analyzed(&program(block_body, "Gain", program_body));

    assert_eq!(codes, ["P4064"]);
}

/// REQ-CVI-analyzer-058: The default of the input is not the value of a
/// constant.
#[spec_test(REQ_CVI_analyzer_058)]
fn analyzer_spec_req_cvi_058_input_constant_has_no_constant_value() {
    let (context, codes) = analyzed(&program("q := k;", "Gain", "inst();"));
    let block = ScopeKind::Named(ScopePath::from(Id::from("Gain")));

    assert!(codes.is_empty(), "codes {codes:?}");
    assert_eq!(
        context.symbols().constant_value(&Id::from("k"), &block),
        None
    );

    let (_, codes) = analyzed(
        "
FUNCTION F : INT
VAR_INPUT CONSTANT
    n : INT := 3;
END_VAR
VAR
    a : ARRAY[1..n] OF INT;
END_VAR
    F := a[1];
END_FUNCTION",
    );
    assert!(!codes.is_empty(), "the bound names an input");
}
