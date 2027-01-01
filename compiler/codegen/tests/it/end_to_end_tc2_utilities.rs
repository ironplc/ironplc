//! End-to-end tests for the `Tc2_Utilities` compatibility library.
//!
//! Pins every test vector from the clean-room behavior specification
//! (`specs/design/library-interfaces/tc2-utilities.md`): the bundled library
//! is activated through the real registry together with the libraries its
//! bodies need -- `Tc2_System` for `T_MaxString` and `Tc2_Standard` for the
//! string functions, as a TwinCAT project references them -- analyzed with
//! user source under the `twincat` profile, compiled, and run on the VM.
//! Every row asserts exact string equality: the spec's formatting is
//! deterministic, digit for digit.

use ironplc_analyzer::stages::analyze_with_library_files;
use ironplc_analyzer::LibraryFiles;
use ironplc_dsl::common::Library;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_parser::parse_program;
use ironplc_sources::libraries::{LibraryName, LibraryRegistry};

use crate::common::{Snapshot, Value};

/// Activates the bundled `Tc2_System` and `Tc2_Utilities`, and the
/// `Tc2_Standard` definition, analyzes them with `source` under the
/// `twincat` profile, compiles, and runs one scan cycle. The full activate →
/// analyze → codegen → VM-run path the acceptance criteria require.
pub(crate) fn run_with_tc2_utilities(source: &str) -> Snapshot {
    let options = CompilerOptions::from_profile(Profile::TwinCat);
    let registry = LibraryRegistry::bundled();
    let mut files = LibraryFiles::new();
    let mut libraries = Vec::new();
    for name in ["Tc2_System", "Tc2_Utilities"] {
        let loaded = registry
            .load(&LibraryName::from(name))
            .unwrap_or_else(|_| panic!("bundled {name} must load"));
        for file in loaded.files {
            files.insert(file, name);
        }
        libraries.push(loaded.library);
    }
    files.activate_definition("Tc2_Standard");
    let user = parse_program(source, &FileId::default(), &options).unwrap();
    let mut analyze_input: Vec<&Library> = libraries.iter().collect();
    analyze_input.push(&user);
    let (analyzed, context) = analyze_with_library_files(&analyze_input, &files, &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );

    Snapshot::run_analyzed(&analyzed, &context, &options)
}

/// Formats one call `LREAL_TO_FMTSTR(x, <precision>, <round>)` where `x` is
/// an LREAL assigned from `value_expr`, and returns the resulting string
/// (`s`). Routing the input through an LREAL variable keeps the value in
/// binary64 — a bare real literal in argument position would resolve as REAL
/// (binary32) — and lets a vector construct its input arithmetically
/// (infinity, NaN).
fn fmt(value_expr: &str, precision: i32, round: bool) -> Value {
    let round = if round { "TRUE" } else { "FALSE" };
    let source = format!(
        "PROGRAM main
VAR
    s : STRING;
    x : LREAL;
END_VAR
    x := {value_expr};
    s := LREAL_TO_FMTSTR(x, {precision}, {round});
END_PROGRAM
"
    );
    run_with_tc2_utilities(&source).read("s")
}

// ---------------------------------------------------------------------------
// Sign, rounding mode, and truncation.
// ---------------------------------------------------------------------------

#[test]
fn end_to_end_when_round_then_rounds_at_last_place() {
    assert_eq!(fmt("123.456", 2, true), "123.46");
}

#[test]
fn end_to_end_when_truncate_then_drops_beyond_last_place() {
    assert_eq!(fmt("123.456", 2, false), "123.45");
}

#[test]
fn end_to_end_when_negative_then_signed() {
    assert_eq!(fmt("-123.456", 2, true), "-123.46");
}

#[test]
fn end_to_end_when_half_then_rounds_away_from_zero_not_bankers() {
    assert_eq!(fmt("2.5", 0, true), "3");
    assert_eq!(fmt("-2.5", 0, true), "-3");
}

#[test]
fn end_to_end_when_half_truncated_then_drops_fraction() {
    assert_eq!(fmt("2.5", 0, false), "2");
}

#[test]
fn end_to_end_when_negative_truncated_then_toward_zero() {
    assert_eq!(fmt("-2.8", 0, false), "-2");
}

// ---------------------------------------------------------------------------
// Carry, padding, and zero.
// ---------------------------------------------------------------------------

#[test]
fn end_to_end_when_fraction_rounds_all_the_way_up_then_carries_into_integer() {
    assert_eq!(fmt("0.996", 2, true), "1.00");
}

#[test]
fn end_to_end_when_negative_truncated_fraction_then_no_carry() {
    assert_eq!(fmt("-0.996", 2, false), "-0.99");
}

#[test]
fn end_to_end_when_fraction_has_leading_zero_then_left_padded() {
    assert_eq!(fmt("1.05", 2, true), "1.05");
}

#[test]
fn end_to_end_when_fraction_shorter_than_precision_then_zero_filled() {
    assert_eq!(fmt("1.5", 3, false), "1.500");
}

#[test]
fn end_to_end_when_zero_then_zero_digits() {
    assert_eq!(fmt("0.0", 2, true), "0.00");
}

#[test]
fn end_to_end_when_negative_zero_then_unsigned() {
    // -0.0 < 0.0 is FALSE, so negative zero renders without a sign. The
    // input is negated from a variable so no constant folding can drop the
    // sign of zero before the call.
    let source = "PROGRAM main
VAR
    s : STRING;
    zero : LREAL;
END_VAR
    zero := 0.0;
    s := LREAL_TO_FMTSTR(-zero, 2, TRUE);
END_PROGRAM
";
    let snapshot = run_with_tc2_utilities(source);
    assert_eq!(snapshot.read("s"), "0.00");
}

// ---------------------------------------------------------------------------
// Precision clamping.
// ---------------------------------------------------------------------------

#[test]
fn end_to_end_when_negative_precision_then_clamped_to_zero() {
    assert_eq!(fmt("1.5", -3, true), "2");
}

#[test]
fn end_to_end_when_precision_above_fifteen_then_clamped_to_fifteen() {
    assert_eq!(fmt("1.5", 100, false), "1.500000000000000");
}

// ---------------------------------------------------------------------------
// Domain boundaries.
// ---------------------------------------------------------------------------

#[test]
fn end_to_end_when_literal_not_representable_then_stored_value_renders() {
    // The literal is not representable in binary64; the stored value — 2^53 —
    // renders exactly.
    assert_eq!(fmt("9007199254740993.0", 0, true), "9007199254740992");
}

#[test]
fn end_to_end_when_large_integral_value_then_exact_digits() {
    // In domain; binary64 values >= 2^52 are integral, so the fraction digits
    // are genuinely zero.
    assert_eq!(fmt("9.0E18", 0, true), "9000000000000000000");
}

#[test]
fn end_to_end_when_at_or_beyond_two_pow_63_then_empty() {
    assert_eq!(fmt("1.0E19", 0, true), "");
    assert_eq!(fmt("-1.0E19", 2, true), "");
}

#[test]
fn end_to_end_when_infinite_then_empty() {
    // Constructed arithmetically at runtime: x * 10.0 with x = 1.0E308
    // overflows to +infinity. The multiply goes through the variable
    // because a constant `1.0E308 * 10.0` is rejected at compile time
    // (P4040).
    assert_eq!(fmt("1.0E308;\n    x := x * 10.0", 2, true), "");
    assert_eq!(fmt("-1.0E308;\n    x := x * 10.0", 2, true), "");
}

#[test]
fn end_to_end_when_nan_then_empty() {
    // Constructed arithmetically: __MOD(1.5, 0.0) is NaN. NaN fails every
    // comparison, so this exercises the deliberate `in = in` domain test.
    assert_eq!(fmt("__MOD(1.5, 0.0)", 2, true), "");
    assert_eq!(fmt("__MOD(1.5, 0.0)", 0, false), "");
}

// ---------------------------------------------------------------------------
// Formal (named) argument passing — the vendor's documented parameter names.
// ---------------------------------------------------------------------------

#[test]
fn end_to_end_when_formal_arguments_then_vendor_names_resolve() {
    let source = "PROGRAM main
VAR
    s : STRING;
    x : LREAL;
END_VAR
    x := 123.456;
    s := LREAL_TO_FMTSTR(in := x, iPrecision := 2, bRound := TRUE);
END_PROGRAM
";
    let snapshot = run_with_tc2_utilities(source);
    assert_eq!(snapshot.read("s"), "123.46");
}

// ---------------------------------------------------------------------------
// TIMESTRUCT — the library's broken-down calendar date and time structure.
// ---------------------------------------------------------------------------

/// Runs a program that declares `t` as `<declaration>`, executes `<body>`,
/// then copies every member of `t`, in declaration order, into `m0`..`m7`.
/// Returns the eight member values.
fn timestruct_members(declaration: &str, body: &str) -> [u32; 8] {
    let source = format!(
        "PROGRAM main
VAR
    t : {declaration};
    m0, m1, m2, m3, m4, m5, m6, m7 : WORD;
END_VAR
    {body}
    m0 := t.wYear;
    m1 := t.wMonth;
    m2 := t.wDayOfWeek;
    m3 := t.wDay;
    m4 := t.wHour;
    m5 := t.wMinute;
    m6 := t.wSecond;
    m7 := t.wMilliseconds;
END_PROGRAM
"
    );
    let snapshot = run_with_tc2_utilities(&source);
    ["m0", "m1", "m2", "m3", "m4", "m5", "m6", "m7"].map(|name| snapshot.read_as::<u32>(name))
}

#[test]
fn end_to_end_when_timestruct_not_assigned_then_every_member_zero() {
    assert_eq!(timestruct_members("TIMESTRUCT", ""), [0; 8]);
}

#[test]
fn end_to_end_when_timestruct_members_assigned_then_read_back() {
    let members = timestruct_members(
        "TIMESTRUCT",
        "t.wYear := 2026; t.wMonth := 12; t.wDay := 11; t.wMilliseconds := 999;",
    );
    assert_eq!(members, [2026, 12, 0, 11, 0, 0, 0, 999]);
}

#[test]
fn end_to_end_when_timestruct_initializer_then_named_members_set() {
    let members = timestruct_members("TIMESTRUCT := (wYear := 2026, wHour := 23)", "");
    assert_eq!(members, [2026, 0, 0, 0, 23, 0, 0, 0]);
}

// ---------------------------------------------------------------------------
// `*_TO_HEXSTR`: hexadecimal formatting.
// ---------------------------------------------------------------------------

/// Runs `body` after declaring `s : T_MaxString` and `declarations`, and
/// returns `s`. The result is read from a `T_MaxString` so that no row is cut
/// by a shorter string variable.
fn hexstr_in(declarations: &str, body: &str) -> Value {
    let source = format!(
        "PROGRAM main
VAR
    s : T_MaxString;
    {declarations}
END_VAR
    {body}
END_PROGRAM
"
    );
    run_with_tc2_utilities(&source).read("s")
}

/// Returns the result of the expression `call`.
fn hexstr(call: &str) -> Value {
    hexstr_in("", &format!("s := {call};"))
}

/// The examples on the `DWORD_TO_HEXSTR` page, where `nCnt` is a `WORD`
/// passed to the `DWORD` input, as on the page.
#[test]
fn end_to_end_when_dword_to_hexstr_documented_examples_then_documented_results() {
    let example = |value: u32, precision: i32, lower: &str| {
        hexstr_in(
            "nCnt : WORD;",
            &format!("nCnt := {value}; s := DWORD_TO_HEXSTR(nCnt, {precision}, {lower});"),
        )
    };
    assert_eq!(example(43981, 1, "FALSE"), "ABCD");
    assert_eq!(example(43981, 1, "TRUE"), "abcd");
    assert_eq!(example(15, 4, "FALSE"), "000F");
    assert_eq!(example(0, 0, "FALSE"), "");
}

/// The examples on the `LWORD_TO_HEXSTR` page, where `nCnt` is an `LWORD`.
#[test]
fn end_to_end_when_lword_to_hexstr_documented_examples_then_documented_results() {
    let example = |value: u32, precision: i32, lower: &str| {
        hexstr_in(
            "nCnt : LWORD;",
            &format!("nCnt := {value}; s := LWORD_TO_HEXSTR(nCnt, {precision}, {lower});"),
        )
    };
    assert_eq!(example(43981, 1, "FALSE"), "ABCD");
    assert_eq!(example(43981, 1, "TRUE"), "abcd");
    assert_eq!(example(15, 4, "FALSE"), "000F");
    assert_eq!(example(0, 0, "FALSE"), "");
}

#[test]
fn end_to_end_when_byte_to_hexstr_full_width_then_zero_and_largest() {
    assert_eq!(
        hexstr("BYTE_TO_HEXSTR(in := 16#00, iPrecision := 2, bLoCase := FALSE)"),
        "00"
    );
    assert_eq!(
        hexstr("BYTE_TO_HEXSTR(in := 16#FF, iPrecision := 2, bLoCase := FALSE)"),
        "FF"
    );
}

#[test]
fn end_to_end_when_word_to_hexstr_full_width_then_zero_and_largest() {
    assert_eq!(
        hexstr("WORD_TO_HEXSTR(in := 16#0000, iPrecision := 4, bLoCase := FALSE)"),
        "0000"
    );
    assert_eq!(
        hexstr("WORD_TO_HEXSTR(in := 16#FFFF, iPrecision := 4, bLoCase := FALSE)"),
        "FFFF"
    );
}

#[test]
fn end_to_end_when_dword_to_hexstr_full_width_then_zero_and_largest() {
    assert_eq!(
        hexstr("DWORD_TO_HEXSTR(in := 16#0000_0000, iPrecision := 8, bLoCase := FALSE)"),
        "00000000"
    );
    assert_eq!(
        hexstr("DWORD_TO_HEXSTR(in := 16#FFFF_FFFF, iPrecision := 8, bLoCase := FALSE)"),
        "FFFFFFFF"
    );
}

#[test]
fn end_to_end_when_lword_to_hexstr_full_width_then_zero_and_largest() {
    assert_eq!(
        hexstr("LWORD_TO_HEXSTR(in := 16#0, iPrecision := 16, bLoCase := FALSE)"),
        "0000000000000000"
    );
    assert_eq!(
        hexstr("LWORD_TO_HEXSTR(in := 16#FFFF_FFFF_FFFF_FFFF, iPrecision := 16, bLoCase := FALSE)"),
        "FFFFFFFFFFFFFFFF"
    );
}

#[test]
fn end_to_end_when_lword_to_hexstr_only_top_bit_then_eight_followed_by_zeros() {
    assert_eq!(
        hexstr("LWORD_TO_HEXSTR(in := 16#8000_0000_0000_0000, iPrecision := 16, bLoCase := FALSE)"),
        "8000000000000000"
    );
}

/// The shape of TcUnit's calls: the result is the second input of a named
/// `CONCAT` that adds the `0x` prefix.
#[test]
fn end_to_end_when_hexstr_concatenated_after_prefix_then_prefixed() {
    assert_eq!(
        hexstr(
            "CONCAT(STR1 := '0x', STR2 := BYTE_TO_HEXSTR(in := 16#0F, iPrecision := 2, bLoCase := FALSE))"
        ),
        "0x0F"
    );
}

#[test]
fn end_to_end_when_hexstr_lower_case_then_lower_case_letters() {
    assert_eq!(
        hexstr("LWORD_TO_HEXSTR(in := 16#FFFF_FFFF_FFFF_FFFF, iPrecision := 16, bLoCase := TRUE)"),
        "ffffffffffffffff"
    );
    assert_eq!(
        hexstr("WORD_TO_HEXSTR(in := 16#00A0, iPrecision := 1, bLoCase := TRUE)"),
        "a0"
    );
}

#[test]
fn end_to_end_when_hexstr_more_digits_than_precision_then_not_truncated() {
    assert_eq!(
        hexstr("DWORD_TO_HEXSTR(in := 16#12345, iPrecision := 2, bLoCase := FALSE)"),
        "12345"
    );
}

#[test]
fn end_to_end_when_hexstr_lower_case_input_left_out_then_upper_case() {
    assert_eq!(hexstr("BYTE_TO_HEXSTR(in := 16#AB, iPrecision := 1)"), "AB");
}

#[test]
fn end_to_end_when_hexstr_zero_with_precision_one_then_one_zero() {
    assert_eq!(
        hexstr("BYTE_TO_HEXSTR(in := 16#00, iPrecision := 1, bLoCase := FALSE)"),
        "0"
    );
}

#[test]
fn end_to_end_when_hexstr_negative_precision_then_counts_as_zero() {
    assert_eq!(
        hexstr("BYTE_TO_HEXSTR(in := 16#00, iPrecision := -5, bLoCase := FALSE)"),
        ""
    );
    assert_eq!(
        hexstr("BYTE_TO_HEXSTR(in := 16#0F, iPrecision := -1, bLoCase := FALSE)"),
        "F"
    );
}

#[test]
fn end_to_end_when_hexstr_precision_above_255_then_padded_to_255() {
    let expected = format!("{}F", "0".repeat(254));
    assert_eq!(
        hexstr("BYTE_TO_HEXSTR(in := 16#0F, iPrecision := 300, bLoCase := FALSE)"),
        expected.as_str()
    );
}
