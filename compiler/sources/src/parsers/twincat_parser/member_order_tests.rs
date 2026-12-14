//! A `.TcPOU` stores a function block's `<Method>` and `<Property>` elements
//! after its `<Implementation>`, but the grammar takes members before the
//! body, so the reader puts the members first. The block's own body then
//! follows them in the combined text while it comes before them in the XML,
//! and its positions must still map back into its own `<Implementation>`.

use super::tests::{
    collect_spans, only_function_block, opts_with_fb_inheritance, test_file_id, FB_WITH_METHOD,
};
use super::*;
use ironplc_dsl::common::FunctionBlockBodyKind;

#[test]
fn parse_when_pou_with_method_then_block_body_is_kept() {
    let library = parse(FB_WITH_METHOD, &test_file_id(), &opts_with_fb_inheritance()).unwrap();
    let function_block = only_function_block(library);

    assert_eq!(function_block.methods.len(), 1);
    assert!(matches!(
        &function_block.body,
        FunctionBlockBodyKind::Statements(statements) if statements.body.len() == 1
    ));
}

#[test]
fn parse_when_pou_with_method_then_block_body_spans_point_into_pou_implementation() {
    let library = parse(FB_WITH_METHOD, &test_file_id(), &opts_with_fb_inheritance()).unwrap();

    // `speed := 0.0;` is the block's own body; the method's is `speed := value;`.
    let body_offset = FB_WITH_METHOD.find("speed := 0.0;").unwrap();
    assert!(collect_spans(library)
        .iter()
        .any(|span| span.start == body_offset));
}

#[test]
fn parse_when_block_body_has_syntax_error_and_method_then_position_points_into_pou_implementation()
{
    let xml = FB_WITH_METHOD.replace("speed := 0.0;", "INVALID SYNTAX HERE !!!");

    let diagnostic = parse(&xml, &test_file_id(), &opts_with_fb_inheritance()).unwrap_err();

    let body_start = xml.find("INVALID").unwrap();
    let method_start = xml.find("<Method ").unwrap();
    assert!(
        (body_start..method_start).contains(&diagnostic.primary.location.start),
        "error at {} should be inside the POU's <Implementation> ({body_start}..{method_start})",
        diagnostic.primary.location.start
    );
}
