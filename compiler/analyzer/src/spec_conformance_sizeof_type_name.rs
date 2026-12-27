//! Spec conformance tests for `SIZEOF` of a type's name
//! (analyzer-owned requirements).
//!
//! See `specs/design/adr-and-pointer-to.md`.

use ironplc_dsl::common::TypeName;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

use crate::stages::analyze;
use crate::test_helpers::NOT_SUPPORTED_CODE;

/// The size that `SIZEOF(Rec)` has in `types`, which declare `Rec`.
fn size_of_rec(types: &str) -> Option<i128> {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let library = parse_program(types, &FileId::default(), &options).unwrap();
    let (_library, context) = analyze(&[&library], &options).unwrap();
    context.size_of_type(&TypeName::from("Rec"))
}

/// A program that writes `SIZEOF(Rec)` in each position a size has, where
/// `Rec` is a structure with the given `members`.
fn sizeof_structure(members: &str) -> String {
    format!(
        "TYPE Rec : STRUCT {members} END_STRUCT; END_TYPE
         PROGRAM main
         VAR CONSTANT K : UDINT := SIZEOF(Rec); END_VAR
         VAR a : ARRAY[1..SIZEOF(Rec)] OF BYTE; n : UDINT; END_VAR
         n := SIZEOF(Rec);
         END_PROGRAM"
    )
}

const SIZEOF_BOOL: &str = "PROGRAM main VAR n : DINT; END_VAR n := SIZEOF(BOOL); END_PROGRAM";

/// The problem codes of analyzing `program` with `allow_sizeof`.
fn analyze_codes(program: &str, allow_sizeof: bool) -> Vec<String> {
    let options = CompilerOptions {
        allow_sizeof,
        ..CompilerOptions::default()
    };
    codes_with(program, &options)
}

/// The problem codes of analyzing `program` in the TwinCAT dialect, which
/// accepts a constant expression in a bound and an initializer.
fn analyze_dialect_codes(program: &str) -> Vec<String> {
    codes_with(program, &CompilerOptions::from_dialect(Dialect::TwinCat))
}

fn codes_with(program: &str, options: &CompilerOptions) -> Vec<String> {
    let library = parse_program(program, &FileId::default(), options).unwrap();
    let (_library, context) = analyze(&[&library], options).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|d| d.code.clone())
        .collect()
}

/// REQ-PTR-analyzer-420
#[spec_test(REQ_PTR_analyzer_420)]
fn analyze_when_sizeof_type_name_and_flag_then_ok() {
    assert!(analyze_codes(SIZEOF_BOOL, true).is_empty());
}

/// REQ-PTR-analyzer-421
#[spec_test(REQ_PTR_analyzer_421)]
fn analyze_when_sizeof_type_name_and_no_flag_then_undeclared_function() {
    assert_eq!(
        analyze_codes(SIZEOF_BOOL, false),
        [Problem::FunctionCallUndeclared.code()]
    );
}

/// REQ-PTR-analyzer-422: the parameter has the very type named, which a
/// type's name is still not a value of.
#[spec_test(REQ_PTR_analyzer_422)]
fn analyze_when_type_name_passed_to_declared_sizeof_then_argument_mismatch() {
    let source = format!(
        "FUNCTION SIZEOF : DINT VAR_INPUT x : BOOL; END_VAR SIZEOF := 7; END_FUNCTION
         {SIZEOF_BOOL}"
    );
    assert_eq!(
        analyze_codes(&source, false),
        [Problem::FunctionCallArgTypeMismatch.code()]
    );
}

/// REQ-PTR-analyzer-423: a bound and a constant's initializer accept only a
/// constant.
#[spec_test(REQ_PTR_analyzer_423)]
fn analyze_when_sizeof_structure_name_in_each_position_then_ok() {
    let source = sizeof_structure("x : DINT; y : DINT;");

    assert!(analyze_dialect_codes(&source).is_empty());
}

/// REQ-PTR-analyzer-424: the size of a variable is no constant.
#[spec_test(REQ_PTR_analyzer_424)]
fn analyze_when_inherited_variable_hides_type_then_bound_is_not_constant() {
    let source = "TYPE Rec : STRUCT x : DINT; END_STRUCT; END_TYPE
         FUNCTION_BLOCK base VAR Rec : DINT; END_VAR END_FUNCTION_BLOCK
         FUNCTION_BLOCK derived EXTENDS base
         VAR a : ARRAY[1..SIZEOF(Rec)] OF BYTE; END_VAR
         END_FUNCTION_BLOCK";

    assert_eq!(
        analyze_dialect_codes(source),
        [Problem::ArrayBoundNotConstantExpression.code()]
    );
}

/// REQ-PTR-analyzer-425: once for each of the three places it is written.
#[spec_test(REQ_PTR_analyzer_425)]
fn analyze_when_sizeof_structure_with_bit_name_then_not_supported_once_each() {
    let source = sizeof_structure("x : BIT;");

    assert_eq!(analyze_dialect_codes(&source), [NOT_SUPPORTED_CODE; 3]);
}

/// REQ-PTR-analyzer-426
#[spec_test(REQ_PTR_analyzer_426)]
fn analyze_when_sizeof_type_name_stored_in_bool_then_return_type_mismatch() {
    let source = "TYPE Rec : STRUCT x : DINT; END_STRUCT; END_TYPE
         PROGRAM main VAR flag : BOOL; END_VAR
         flag := SIZEOF(BOOL); flag := SIZEOF(Rec); flag := SIZEOF(flag);
         END_PROGRAM";

    assert_eq!(
        analyze_dialect_codes(source),
        [Problem::FunctionCallReturnTypeMismatch.code(); 3]
    );
}

/// REQ-PTR-analyzer-427: 3 bytes of padding before `b`, and 7 after `c`.
#[spec_test(REQ_PTR_analyzer_427)]
fn size_of_type_when_structure_needs_padding_then_included() {
    let types = "TYPE Rec : STRUCT a : BYTE; b : DINT; l : LREAL; c : BYTE; END_STRUCT; END_TYPE";

    assert_eq!(size_of_rec(types), Some(24));
}

/// REQ-PTR-analyzer-428
#[spec_test(REQ_PTR_analyzer_428)]
fn size_of_type_when_pack_mode_then_limits_padding() {
    let sizes = ["0", "1", "2", "4", "8", "3"].map(|mode| {
        size_of_rec(&format!(
            "{{attribute 'pack_mode' := '{mode}'}}
             TYPE Rec : STRUCT a : BYTE; l : LREAL; END_STRUCT; END_TYPE"
        ))
    });

    assert_eq!(
        sizes,
        [Some(9), Some(9), Some(10), Some(12), Some(16), None]
    );
}

/// REQ-PTR-analyzer-429: `Bits` has no size, so neither has `b`, nor an
/// array of them.
#[spec_test(REQ_PTR_analyzer_429)]
fn analyze_when_sizeof_structure_variable_then_not_supported_only_if_name_is() {
    let source = "TYPE Rec : STRUCT a : BYTE; b : DINT; END_STRUCT; END_TYPE
         TYPE Bits : STRUCT x : BIT; END_STRUCT; END_TYPE
         PROGRAM main
         VAR r : Rec; rs : ARRAY[1..2] OF Rec; b : Bits; bs : ARRAY[1..2] OF Bits; n : UDINT; END_VAR
         n := SIZEOF(r); n := SIZEOF(rs); n := SIZEOF(b); n := SIZEOF(bs);
         END_PROGRAM";

    assert_eq!(analyze_dialect_codes(source), [NOT_SUPPORTED_CODE; 2]);
}
