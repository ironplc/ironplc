//! Spec conformance tests for `POINTER TO`, `REFERENCE TO` and `REF_TO`
//! declared directly as global variables (`VAR_GLOBAL`) and as external
//! declarations of them (`VAR_EXTERNAL`) (parser-owned requirements).
//!
//! Each test is annotated with `#[spec_test(REQ_..._parser_NNN)]`, which adds
//! `#[test]` and references a build-script-generated constant so the test fails
//! to compile if the requirement is removed from the spec. The
//! `all_spec_requirements_have_tests` meta-test in `spec_conformance` asserts
//! every parser-owned requirement has a test.
//!
//! See `specs/design/adr-and-pointer-to.md` and
//! `specs/design/reference-to-twincat.md`.

use dsl::common::{
    DeclarationQualifier, InitialValueAssignmentKind, Library, LibraryElementKind, RefSyntax,
    ReferenceInitialValue, VarDecl, VariableType,
};
use dsl::configuration::ConfigurationDeclaration;
use dsl::core::FileId;
use ironplc_test::cast;
use spec_test_macro::spec_test;

use crate::options::{CompilerOptions, Dialect};

fn parse(source: &str, options: &CompilerOptions) -> Library {
    crate::parse_program(source, &FileId::default(), options).unwrap()
}

/// A configuration whose `VAR_GLOBAL` block is `globals`.
fn configuration(globals: &str) -> String {
    format!(
        "CONFIGURATION C
{globals}
RESOURCE R ON PLC
PROGRAM I : P1;
END_RESOURCE
END_CONFIGURATION
PROGRAM P1
;
END_PROGRAM"
    )
}

fn configuration_of(lib: &Library) -> &ConfigurationDeclaration {
    cast!(
        &lib.elements[0],
        LibraryElementKind::ConfigurationDeclaration
    )
}

fn first_global(lib: &Library) -> &VarDecl {
    &configuration_of(lib).global_var[0]
}

/// REQ-PTR-parser-220: `p : POINTER TO INT;` in a `VAR_GLOBAL` block yields a
/// global variable whose reference initializer is tagged
/// `RefSyntax::PointerTo`.
#[spec_test(REQ_PTR_parser_220)]
fn parser_spec_req_ptr_220_global_pointer_to_is_tagged() {
    let lib = parse(
        &configuration("VAR_GLOBAL\n  p : POINTER TO INT;\nEND_VAR"),
        &CompilerOptions::from_dialect(Dialect::TwinCat),
    );
    let global = first_global(&lib);
    assert_eq!(global.var_type, VariableType::Global);
    let init = cast!(&global.initializer, InitialValueAssignmentKind::Reference);
    assert_eq!(init.syntax, RefSyntax::PointerTo);
    assert_eq!(init.target.type_name().unwrap().to_string(), "INT");
    assert!(init.initial_value.is_none());
}

/// REQ-PTR-parser-221: A global `POINTER TO` declaration keeps its initial
/// value and its block's qualifier.
#[spec_test(REQ_PTR_parser_221)]
fn parser_spec_req_ptr_221_global_pointer_to_keeps_initial_value_and_qualifier() {
    let lib = parse(
        &configuration("VAR_GLOBAL CONSTANT\n  p : POINTER TO INT := NULL;\nEND_VAR"),
        &CompilerOptions::from_dialect(Dialect::Codesys),
    );
    let global = first_global(&lib);
    assert_eq!(global.qualifier, DeclarationQualifier::Constant);
    let init = cast!(&global.initializer, InitialValueAssignmentKind::Reference);
    assert_eq!(init.syntax, RefSyntax::PointerTo);
    assert!(matches!(
        init.initial_value,
        Some(ReferenceInitialValue::Null(_))
    ));
}

/// REQ-PTR-parser-222: `p : POINTER TO INT;` in a `VAR_EXTERNAL` block yields
/// an external variable whose reference initializer is tagged
/// `RefSyntax::PointerTo`.
#[spec_test(REQ_PTR_parser_222)]
fn parser_spec_req_ptr_222_external_pointer_to_is_tagged() {
    let lib = parse(
        "PROGRAM P1
VAR_EXTERNAL
  p : POINTER TO INT;
END_VAR
;
END_PROGRAM",
        &CompilerOptions::from_dialect(Dialect::TwinCat),
    );
    let prog = cast!(&lib.elements[0], LibraryElementKind::ProgramDeclaration);
    let external = &prog.variables[0];
    assert_eq!(external.var_type, VariableType::External);
    let init = cast!(&external.initializer, InitialValueAssignmentKind::Reference);
    assert_eq!(init.syntax, RefSyntax::PointerTo);
}

/// REQ-PTR-parser-223: With `allow_pointer_to` off, `p : POINTER TO INT;` in a
/// `VAR_GLOBAL` block is a syntax error.
#[spec_test(REQ_PTR_parser_223)]
fn parser_spec_req_ptr_223_global_pointer_to_without_flag_is_rejected() {
    let result = crate::parse_program(
        &configuration("VAR_GLOBAL\n  p : POINTER TO INT;\nEND_VAR"),
        &FileId::default(),
        &CompilerOptions::default(),
    );
    assert!(result.is_err());
}

/// REQ-RTO-parser-230: `r : REFERENCE TO INT;` in a `VAR_GLOBAL` block
/// yields a global variable whose reference initializer is tagged
/// `RefSyntax::ReferenceTo`.
#[spec_test(REQ_RTO_parser_230)]
fn parser_spec_req_rto_230_global_reference_to_is_tagged() {
    let lib = parse(
        &configuration("VAR_GLOBAL\n  r : REFERENCE TO INT;\nEND_VAR"),
        &CompilerOptions::from_dialect(Dialect::TwinCat),
    );
    let global = first_global(&lib);
    assert_eq!(global.var_type, VariableType::Global);
    let init = cast!(&global.initializer, InitialValueAssignmentKind::Reference);
    assert_eq!(init.syntax, RefSyntax::ReferenceTo);
}

/// REQ-RTO-parser-231: With `allow_reference_to` off, `r : REFERENCE TO INT;`
/// in a `VAR_GLOBAL` block is a syntax error.
#[spec_test(REQ_RTO_parser_231)]
fn parser_spec_req_rto_231_global_reference_to_without_flag_is_rejected() {
    let result = crate::parse_program(
        &configuration("VAR_GLOBAL\n  r : REFERENCE TO INT;\nEND_VAR"),
        &FileId::default(),
        &CompilerOptions::default(),
    );
    assert!(result.is_err());
}
