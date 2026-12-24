//! `SIZEOF` of an elementary type's name (`SIZEOF(BOOL)`).
//!
//! See `specs/design/adr-and-pointer-to.md`.

use super::common::*;
use crate::options::Dialect;
use dsl::common::{ConstantKind, TypeName};
use dsl::textual::ExprKind;
use spec_test_macro::spec_test;

/// Parses `value` assigned in a program, in the `twincat` dialect, where
/// every elementary type's name is a keyword.
fn parse_value(value: &str) -> Result<ExprKind, Diagnostic> {
    let source = format!("PROGRAM main VAR n : DINT; END_VAR n := {value}; END_PROGRAM");
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let library = parse_program(&source, &FileId::default(), &options)?;
    let assignment = cast!(only_statement(&library), StmtKind::Assignment);
    Ok(assignment.value.kind.clone())
}

/// The one argument of the call of `SIZEOF` that `value` is, which has to be
/// positional.
fn sizeof_argument(value: &str) -> ExprKind {
    let call = cast!(parse_value(value).unwrap(), ExprKind::Function);
    assert_eq!(call.name, dsl::core::Id::from("SIZEOF"));
    assert_eq!(call.param_assignment.len(), 1);
    cast!(
        &call.param_assignment[0],
        ParamAssignmentKind::PositionalInput
    )
    .expr
    .kind
    .clone()
}

/// REQ-PTR-parser-420
#[spec_test(REQ_PTR_parser_420)]
fn sizeof_when_elementary_type_name_then_type_name_argument() {
    for name in [
        "BOOL",
        "BYTE",
        "WORD",
        "DWORD",
        "LWORD",
        "SINT",
        "USINT",
        "INT",
        "UINT",
        "DINT",
        "UDINT",
        "LINT",
        "ULINT",
        "REAL",
        "LREAL",
        "TIME",
        "LTIME",
        "DATE",
        "LDATE",
        "TIME_OF_DAY",
        "LTIME_OF_DAY",
        "DATE_AND_TIME",
        "LDATE_AND_TIME",
    ] {
        let argument = sizeof_argument(&format!("SIZEOF({name})"));
        assert_eq!(argument, ExprKind::TypeName(TypeName::from(name)));
    }
}

#[test]
fn sizeof_when_lower_case_then_type_name_argument() {
    let argument = sizeof_argument("sizeof(bool)");
    assert_eq!(argument, ExprKind::TypeName(TypeName::from("BOOL")));
}

/// REQ-PTR-parser-421
#[spec_test(REQ_PTR_parser_421)]
fn sizeof_when_typed_literal_then_literal_argument() {
    for literal in ["INT#5", "BOOL#TRUE", "WORD#16#FF", "T#5s", "LREAL#1.5"] {
        let argument = sizeof_argument(&format!("SIZEOF({literal})"));
        assert!(
            matches!(argument, ExprKind::Const(_)),
            "{literal} parsed as {argument:?}"
        );
    }
    let typed = cast!(sizeof_argument("SIZEOF(INT#5)"), ExprKind::Const);
    assert!(cast!(typed, ConstantKind::IntegerLiteral)
        .data_type
        .is_some());
}

/// The code `value` reports when it does not parse.
fn error_code(value: &str) -> String {
    parse_value(value).expect_err(value).code
}

/// REQ-PTR-parser-422
#[spec_test(REQ_PTR_parser_422)]
fn type_name_when_not_sizeof_argument_then_syntax_error() {
    for value in ["BOOL", "ABS(INT)", "SIZEOF(INT) + INT", "SIZEOF(INT, INT)"] {
        assert_eq!(error_code(value), "P0002", "{value}");
    }
}

/// REQ-PTR-parser-423
#[spec_test(REQ_PTR_parser_423)]
fn sizeof_when_string_or_bit_type_name_then_syntax_error() {
    for name in ["STRING", "WSTRING", "BIT"] {
        let value = format!("SIZEOF({name})");
        assert_eq!(error_code(&value), "P0002", "{value}");
    }
}
