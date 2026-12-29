//! End-to-end tests for TwinCAT's overloaded `TO_STRING`, which the `twincat`
//! base set declares as an overload of its typed conversions (ADR-0094).
//!
//! Pins the clean-room specification
//! (`specs/design/library-interfaces/twincat-to-string.md`): the operand's
//! type selects the typed conversion, so `TO_STRING(x)` gives the text
//! `<type of x>_TO_STRING(x)` gives.

use ironplc_analyzer::stages::analyze;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_parser::parse_program;

use crate::common::{Snapshot, Value};

/// Analyzes `source` with the `twincat` profile, compiles, and runs one
/// scan cycle.
fn run_twincat(source: &str) -> Snapshot {
    let options = CompilerOptions::from_profile(Profile::TwinCat);
    let user = parse_program(source, &FileId::default(), &options).unwrap();
    let (analyzed, context) = analyze(&[&user], &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );
    Snapshot::run_analyzed(&analyzed, &context, &options)
}

fn text(snapshot: &Snapshot, name: &str) -> String {
    match snapshot.read(name) {
        Value::Str(text) => text,
        other => panic!("{name} must read as a string, got {other:?}"),
    }
}

/// `TO_STRING` gives the text of the typed conversion of its operand's type:
/// a `UINT`, a `UINT` subrange, a `BOOL` and a `TIME`, and an untyped integer
/// literal.
#[spec_test_macro::spec_test(REQ_BSD_codegen_009)]
fn end_to_end_when_twincat_to_string_then_text_of_typed_conversion() {
    let snapshot = run_twincat(
        "TYPE Count : UINT(0..100); END_TYPE \
         PROGRAM main VAR \
           u : UINT := 42; n : Count := 42; b : BOOL := TRUE; t : TIME := T#12ms; \
           su, tu, sn, tn, sb, tb, st, tt, sl : STRING; \
         END_VAR \
         su := TO_STRING(u); tu := UINT_TO_STRING(u); \
         sn := TO_STRING(n); tn := UINT_TO_STRING(n); \
         sb := TO_STRING(b); tb := BOOL_TO_STRING(b); \
         st := TO_STRING(t); tt := TIME_TO_STRING(t); \
         sl := TO_STRING(342); \
         END_PROGRAM",
    );

    assert_eq!(text(&snapshot, "su"), "42");
    assert_eq!(text(&snapshot, "su"), text(&snapshot, "tu"));
    assert_eq!(text(&snapshot, "sn"), "42");
    assert_eq!(text(&snapshot, "sn"), text(&snapshot, "tn"));
    assert_eq!(text(&snapshot, "sb"), "TRUE");
    assert_eq!(text(&snapshot, "sb"), text(&snapshot, "tb"));
    assert_eq!(text(&snapshot, "st"), "T#12ms");
    assert_eq!(text(&snapshot, "st"), text(&snapshot, "tt"));
    assert_eq!(text(&snapshot, "sl"), "342");
}

/// TcUnit's operand: a `UINT` subrange member of a structure in an array.
/// (TcUnit passes the result to `CONCAT`, which the `twincat` profile has
/// only through `Tc2_Standard`.)
#[test]
fn end_to_end_when_twincat_to_string_of_subrange_member_then_its_text() {
    let snapshot = run_twincat(
        "TYPE Result : STRUCT NumberOfTests : UINT(0..100); END_STRUCT; END_TYPE \
         PROGRAM main VAR r : ARRAY[1..2] OF Result; i : INT := 2; s : STRING; END_VAR \
         r[2].NumberOfTests := 7; \
         s := TO_STRING(r[i].NumberOfTests); \
         END_PROGRAM",
    );

    assert_eq!(text(&snapshot, "s"), "7");
}

/// Each implementation of the overload is reached through `TO_STRING`, a
/// date, a time of day and a real among them.
#[test]
fn end_to_end_when_twincat_to_string_of_each_type_then_its_conversion() {
    let snapshot = run_twincat(
        "PROGRAM main VAR \
           si : SINT := -5; w : WORD := 16#FF; d : DATE := D#2019-01-20; \
           td : TOD := TOD#06:21:11.492; lr : LREAL := 1.5; \
           s1, s2, s3, s4, s5, t5 : STRING; \
         END_VAR \
         s1 := TO_STRING(si); s2 := TO_STRING(w); s3 := TO_STRING(d); \
         s4 := TO_STRING(td); s5 := TO_STRING(lr); t5 := LREAL_TO_STRING(lr); \
         END_PROGRAM",
    );

    assert_eq!(text(&snapshot, "s1"), "-5");
    assert_eq!(text(&snapshot, "s2"), "255");
    assert_eq!(text(&snapshot, "s3"), "D#2019-01-20");
    assert_eq!(text(&snapshot, "s4"), "TOD#06:21:11.492");
    assert_eq!(text(&snapshot, "s5"), text(&snapshot, "t5"));
}
