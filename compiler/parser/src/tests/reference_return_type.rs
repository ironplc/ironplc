//! `REFERENCE TO` and `POINTER TO` spelled in place as the return type of a
//! function, method or property (`--allow-reference-to`, `--allow-pointer-to`).

use super::common::*;
use dsl::common::RefSyntax;
use spec_test_macro::spec_test;

fn reference_options() -> CompilerOptions {
    CompilerOptions {
        allow_reference_to: true,
        allow_pointer_to: true,
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    }
}

fn parse_with_references(source: &str) -> Library {
    let result = parse_program(source, &FileId::default(), &reference_options());
    assert!(result.is_ok(), "Parse failed: {:?}", result.err());
    result.unwrap()
}

/// The return type of the first method of the first function block.
fn method_return_type(lib: &Library) -> &FunctionReturnType {
    let fb = cast!(
        &lib.elements[0],
        LibraryElementKind::FunctionBlockDeclaration
    );
    fb.methods[0].return_type.as_ref().unwrap()
}

/// REQ-RTO-parser-240: an in-place `REFERENCE TO T` return type is a tagged `Reference` return type.
#[spec_test(REQ_RTO_parser_240)]
fn parser_spec_req_rto_240_method_returns_reference_to_then_reference_return_type() {
    let source = "FUNCTION_BLOCK FB
METHOD GetResults : REFERENCE TO ST_Results
END_METHOD
END_FUNCTION_BLOCK";
    let lib = parse_with_references(source);

    let reference = cast!(method_return_type(&lib), FunctionReturnType::Reference);
    assert_eq!(reference.spec.syntax, RefSyntax::ReferenceTo);
    assert_eq!(
        reference.spec.target,
        ReferenceTarget::Named(TypeName::from("ST_Results"))
    );
    // The span covers the whole type, from its keyword to its target.
    let span = &reference.span;
    assert_eq!(&source[span.start..span.end], "REFERENCE TO ST_Results");
}

/// REQ-PTR-parser-230: an in-place `POINTER TO T` return type is a tagged `Reference` return type.
#[spec_test(REQ_PTR_parser_230)]
fn parser_spec_req_ptr_230_function_returns_pointer_to_then_pointer_return_type() {
    let lib = parse_with_references(
        "FUNCTION F : POINTER TO INT
F := F;
END_FUNCTION",
    );

    let func = cast!(&lib.elements[0], LibraryElementKind::FunctionDeclaration);
    let reference = cast!(
        func.return_type.as_ref().unwrap(),
        FunctionReturnType::Reference
    );
    assert_eq!(reference.spec.syntax, RefSyntax::PointerTo);
    assert_eq!(
        reference.spec.target,
        ReferenceTarget::Named(TypeName::from("INT"))
    );
}

#[test]
fn parse_when_interface_method_returns_reference_to_then_reference_return_type() {
    let lib = parse_with_references(
        "INTERFACE I_Results
METHOD GetResults : REFERENCE TO ST_Results
END_METHOD
END_INTERFACE",
    );

    let itf = cast!(&lib.elements[0], LibraryElementKind::InterfaceDeclaration);
    let reference = cast!(
        itf.methods[0].return_type.as_ref().unwrap(),
        FunctionReturnType::Reference
    );
    assert_eq!(reference.spec.syntax, RefSyntax::ReferenceTo);
}

#[test]
fn parse_when_return_type_is_pointer_to_pointer_then_nested_reference_target() {
    let lib = parse_with_references(
        "FUNCTION F : POINTER TO POINTER TO INT
F := F;
END_FUNCTION",
    );

    let func = cast!(&lib.elements[0], LibraryElementKind::FunctionDeclaration);
    let reference = cast!(
        func.return_type.as_ref().unwrap(),
        FunctionReturnType::Reference
    );
    let inner = cast!(&reference.spec.target, ReferenceTarget::Reference);
    assert_eq!(inner.syntax, RefSyntax::PointerTo);
    assert_eq!(inner.target, ReferenceTarget::Named(TypeName::from("INT")));
}

/// REQ-RTO-parser-241: without `allow_reference_to`, a `REFERENCE TO T` return type is a syntax error.
#[spec_test(REQ_RTO_parser_241)]
fn parser_spec_req_rto_241_reference_return_type_and_flag_off_then_syntax_error() {
    let options = CompilerOptions {
        allow_pointer_to: true,
        ..CompilerOptions::default()
    };
    let result = parse_program(
        "FUNCTION F : REFERENCE TO INT
F := F;
END_FUNCTION",
        &FileId::default(),
        &options,
    );
    assert_eq!(result.unwrap_err().code, "P0002");
}

/// REQ-PTR-parser-231: without `allow_pointer_to`, a `POINTER TO T` return type is a syntax error.
#[spec_test(REQ_PTR_parser_231)]
fn parser_spec_req_ptr_231_pointer_return_type_and_flag_off_then_syntax_error() {
    let options = CompilerOptions {
        allow_reference_to: true,
        ..CompilerOptions::default()
    };
    let result = parse_program(
        "FUNCTION F : POINTER TO INT
F := F;
END_FUNCTION",
        &FileId::default(),
        &options,
    );
    assert_eq!(result.unwrap_err().code, "P0002");
}

/// REQ-RTO-parser-242: IEC 61131-3 reaches a reference result only through a
/// named type, so the `REF_TO` spelling is not accepted in place, even with
/// every flag on.
#[spec_test(REQ_RTO_parser_242)]
fn parser_spec_req_rto_242_ref_to_return_type_in_place_then_syntax_error() {
    let options = CompilerOptions {
        allow_ref_to: true,
        ..reference_options()
    };
    let result = parse_program(
        "FUNCTION F : REF_TO INT
F := F;
END_FUNCTION",
        &FileId::default(),
        &options,
    );
    assert_eq!(result.unwrap_err().code, "P0002");
}
