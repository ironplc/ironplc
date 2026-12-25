//! Spec conformance tests for the operands of `SHL`, `SHR`, `ROL` and `ROR`
//! (analyzer-owned requirements).
//!
//! See `specs/design/bit-shift-operands.md`.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::stages::analyze;

/// The problem codes of `result := expr;` with `a` and `n` of the named types
/// and `result` of the type of `a`.
fn codes(value: &str, count: &str, expr: &str, options: &CompilerOptions) -> Vec<String> {
    let program = format!(
        "PROGRAM main
VAR
    a : {value};
    n : {count};
    result : {value};
END_VAR
    result := {expr};
END_PROGRAM"
    );
    let library = parse_program(&program, &FileId::default(), options).unwrap();
    let (_library, context) = analyze(&[&library], options).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|d| d.code.clone())
        .collect()
}

fn integer_shift() -> CompilerOptions {
    CompilerOptions {
        allow_integer_bit_shift: true,
        ..CompilerOptions::default()
    }
}

fn cross_family_widening() -> CompilerOptions {
    CompilerOptions {
        allow_cross_family_widening: true,
        ..CompilerOptions::default()
    }
}

/// REQ-BS-analyzer-001: each function takes each integer type with the flag,
/// and gives the type of the value.
#[spec_test(REQ_BS_analyzer_001)]
#[rstest]
fn analyzer_spec_req_bs_001_integer_value_is_clean_with_flag(
    #[values("SHL", "SHR", "ROL", "ROR")] function: &str,
    #[values("SINT", "INT", "DINT", "LINT", "USINT", "UINT", "UDINT", "ULINT")] value: &str,
) {
    let expr = format!("{function}(a, 1)");
    assert!(codes(value, "INT", &expr, &integer_shift()).is_empty());
}

/// REQ-BS-analyzer-001: the vendor dialects enable the flag.
#[spec_test(REQ_BS_analyzer_001)]
#[rstest]
fn analyzer_spec_req_bs_001_integer_value_is_clean_in_vendor_dialects(
    #[values(Dialect::Rusty, Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
    #[values("SHL(a, n)", "SHR(IN := a, N := n)", "ROL(a, n)", "ROR(a, n)")] expr: &str,
) {
    let options = CompilerOptions::from_dialect(dialect);
    assert!(codes("INT", "BYTE", expr, &options).is_empty());
}

/// REQ-BS-analyzer-001: the result is an integer, so it is held to its
/// target's type as one.
#[spec_test(REQ_BS_analyzer_001)]
fn analyzer_spec_req_bs_001_result_has_the_type_of_the_value() {
    assert_eq!(
        codes("SINT", "DINT", "SHR(n, 1)", &integer_shift()),
        ["P4027"]
    );
}

/// REQ-BS-analyzer-002: without the flag an integer is one P4131, whatever
/// else the call would be reported for.
#[spec_test(REQ_BS_analyzer_002)]
#[rstest]
#[case::shl("INT", "SHL(a, 1)")]
#[case::shr("UINT", "SHR(a, 1)")]
#[case::rol("DINT", "ROL(a, 1)")]
#[case::ror("ULINT", "ROR(IN := a, N := 1)")]
#[case::result_of_other_type("WORD", "SHR(n, 1)")]
fn analyzer_spec_req_bs_002_integer_value_is_p4131_without_flag(
    #[case] value: &str,
    #[case] expr: &str,
    #[values(Dialect::Iec61131_3Ed2, Dialect::Iec61131_3Ed3)] dialect: Dialect,
) {
    let options = CompilerOptions::from_dialect(dialect);
    assert_eq!(codes(value, "INT", expr, &options), ["P4131"]);
}

/// REQ-BS-analyzer-003: a bit-string count needs the widening flag.
#[spec_test(REQ_BS_analyzer_003)]
#[rstest]
#[case::byte("BYTE", true)]
#[case::word("WORD", true)]
#[case::dword("DWORD", true)]
#[case::lword("LWORD", false)]
#[case::bool("BOOL", false)]
fn analyzer_spec_req_bs_003_bit_string_count_needs_widening_flag(
    #[case] count: &str,
    #[case] with_flag: bool,
    #[values("SHL(a, n)", "SHR(a, n)", "ROL(a, n)", "ROR(a, n)")] expr: &str,
) {
    let found = codes("DWORD", count, expr, &cross_family_widening());
    assert_eq!(found.is_empty(), with_flag, "{found:?}");
    assert_eq!(
        codes("DWORD", count, expr, &CompilerOptions::default()),
        ["P4026"]
    );
    // The integer shift flag is about the value, not the count.
    assert_eq!(codes("DWORD", count, expr, &integer_shift()), ["P4026"]);
}

/// REQ-BS-analyzer-004: no dialect shifts a `BOOL`, a real or a duration.
#[spec_test(REQ_BS_analyzer_004)]
#[rstest]
#[case::bool("BOOL", "P4087")]
#[case::real("REAL", "P4026")]
#[case::time("TIME", "P4026")]
fn analyzer_spec_req_bs_004_other_value_is_rejected_in_every_dialect(
    #[case] value: &str,
    #[case] code: &str,
) {
    for dialect in Dialect::ALL {
        let options = CompilerOptions::from_dialect(*dialect);
        assert_eq!(
            codes(value, "INT", "SHR(a, 1)", &options),
            [code],
            "{dialect:?}"
        );
    }
}
