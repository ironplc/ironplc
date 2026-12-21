//! What analysis says about a TwinCAT program that uses `Tc2_Standard`'s
//! names, with and without the definition activated.

use ironplc_dsl::common::Library;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_problems::Problem;

use crate::stages::analyze;
use crate::test_helpers::{analyze_with_tc2_standard, codes, diagnostic_codes};

fn parse(source: &str, options: &CompilerOptions) -> Library {
    ironplc_parser::parse_program(source, &FileId::default(), options).expect("parses")
}

/// A program with a `STRING` `s` and `t`, an `INT` `n`, and `decl` among its
/// variables, whose body is `body`.
fn program(decl: &str, body: &str) -> String {
    format!(
        "PROGRAM main
VAR s : STRING; t : STRING; n : INT; {decl} END_VAR
{body}
END_PROGRAM"
    )
}

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// The problem codes of `source` under `options`, with `Tc2_Standard`
/// activated.
fn codes_with_tc2_standard(source: &str, options: &CompilerOptions) -> Vec<String> {
    let library = parse(source, options);
    let (_, context) = analyze_with_tc2_standard(&[&library], options).expect("analyzes");
    diagnostic_codes(context.diagnostics())
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// The problem codes of `source` under `options`, with no library.
fn codes_without(source: &str, options: &CompilerOptions) -> Vec<String> {
    let library = parse(source, options);
    let (_, context) = analyze(&[&library], options).expect("analyzes");
    diagnostic_codes(context.diagnostics())
        .into_iter()
        .map(str::to_string)
        .collect()
}

// REQ-BSD-analyzer-007
#[test]
fn analyze_when_twincat_without_tc2_standard_then_len_undeclared() {
    let codes_found = codes_without(&program("", "n := LEN(STR := s);"), &twincat());

    assert_eq!(codes_found, codes(&[Problem::FunctionCallUndeclared]));
}

// REQ-BSD-analyzer-007
#[test]
fn analyze_when_twincat_without_tc2_standard_then_ton_undeclared_type() {
    let codes_found = codes_without(&program("timer : TON;", ""), &twincat());

    assert_eq!(codes_found, codes(&[Problem::UndeclaredUnknownType]));
}

// REQ-BSD-analyzer-013
#[test]
fn analyze_when_tc2_standard_then_len_of_str_binds() {
    let codes_found = codes_with_tc2_standard(&program("", "n := LEN(STR := s);"), &twincat());

    assert!(codes_found.is_empty(), "{codes_found:?}");
}

// REQ-BSD-analyzer-014
#[test]
fn analyze_when_tc2_standard_then_len_of_in_undeclared_input() {
    let codes_found = codes_with_tc2_standard(&program("", "n := LEN(IN := s);"), &twincat());

    assert_eq!(
        codes_found,
        codes(&[Problem::FunctionCallNamedArgUndeclared])
    );
}

// REQ-BSD-analyzer-015
#[test]
fn analyze_when_tc2_standard_then_concat_of_str1_and_str2_binds() {
    let codes_found = codes_with_tc2_standard(
        &program("", "s := CONCAT(STR1 := s, STR2 := t);"),
        &twincat(),
    );

    assert!(codes_found.is_empty(), "{codes_found:?}");
}

// REQ-BSD-analyzer-015
#[test]
fn analyze_when_tc2_standard_then_concat_of_three_wrong_count() {
    let codes_found = codes_with_tc2_standard(&program("", "s := CONCAT(s, t, s);"), &twincat());

    assert_eq!(codes_found, codes(&[Problem::FunctionCallWrongArgCount]));
}

#[test]
fn analyze_when_tc2_standard_then_its_blocks_and_w_functions_bind() {
    let codes_found = codes_with_tc2_standard(
        &program(
            "w : WSTRING; c : CTU; r : RS; tm : TON; trig : R_TRIG;",
            "c(CU := TRUE, RESET := FALSE, PV := 3);
r(SET := TRUE, RESET1 := FALSE);
tm(IN := r.Q1, PT := T#1s);
trig(CLK := tm.Q);
n := WLEN(STR := w) + WORD_TO_INT(c.CV);
w := WCONCAT(STR1 := w, STR2 := w);
s := LEFT(STR := s, SIZE := 3);",
        ),
        &twincat(),
    );

    assert!(codes_found.is_empty(), "{codes_found:?}");
}

// REQ-BSD-analyzer-016
#[test]
fn analyze_when_iec_base_set_and_tc2_standard_then_duplicates() {
    let codes_found = codes_with_tc2_standard(&program("", "n := 1;"), &CompilerOptions::default());

    assert!(
        codes_found.contains(&Problem::FunctionDeclNameDuplicated.code().to_string()),
        "{codes_found:?}"
    );
    assert!(
        codes_found.contains(&Problem::StdlibTypeRedefinition.code().to_string()),
        "{codes_found:?}"
    );
}

// REQ-BSD-analyzer-017
#[test]
fn analyze_when_tc2_standard_prefix_then_names_its_entries() {
    let options = CompilerOptions {
        allow_qualified_names: true,
        ..twincat()
    };
    let codes_found = codes_with_tc2_standard(
        &program(
            "timer : Tc2_Standard.TON;",
            "n := Tc2_Standard.LEN(STR := s);",
        ),
        &options,
    );

    assert!(codes_found.is_empty(), "{codes_found:?}");
}
