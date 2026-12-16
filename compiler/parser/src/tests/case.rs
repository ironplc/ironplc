//! CASE statement label parsing.

use super::common::*;

#[test]
fn parse_when_case_branch_empty_and_followed_by_another_label_then_ok() {
    // An empty CASE branch isn't strict IEC 61131-3 (the standard only
    // allows an explicit empty statement, `5: ;`) -- this is the
    // `--allow-missing-semicolon` extension filling in the
    // dropped `;`, so it must be gated behind that flag.
    let source = "
FUNCTION_BLOCK FB_Example
VAR
    x : INT;
    y : INT;
END_VAR
CASE x OF
    1: y := 1;
    5: (* no statement here, falls through to nothing *)
    10: y := 3;
END_CASE;
END_FUNCTION_BLOCK";
    let library =
        parse_program(source, &FileId::default(), &with_missing_semicolon_flag()).unwrap();
    let case = extract_case(&library);
    assert_eq!(case.statement_groups.len(), 3);
    assert!(case.statement_groups[1].statements.is_empty());
}

#[test]
fn parse_when_case_branch_empty_and_last_before_end_case_then_ok() {
    let source = "
FUNCTION_BLOCK FB_Example
VAR
    x : INT;
    y : INT;
END_VAR
CASE x OF
    1: y := 1;
    5: (* no statement here *)
END_CASE;
END_FUNCTION_BLOCK";
    let library =
        parse_program(source, &FileId::default(), &with_missing_semicolon_flag()).unwrap();
    let case = extract_case(&library);
    assert_eq!(case.statement_groups.len(), 2);
    assert!(case.statement_groups[1].statements.is_empty());
}

#[test]
fn parse_when_case_branch_empty_and_flag_not_set_then_err() {
    // Strict IEC 61131-3 (the default dialect) must still reject this --
    // only `--allow-missing-semicolon` fills in the dropped `;`.
    let source = "
FUNCTION_BLOCK FB_Example
VAR
    x : INT;
    y : INT;
END_VAR
CASE x OF
    1: y := 1;
    5: (* no statement here *)
END_CASE;
END_FUNCTION_BLOCK";
    let result = parse_program(source, &FileId::default(), &CompilerOptions::default());
    assert!(result.is_err());
}

/// A CASE over an enumeration with the given branches.
fn enum_case_source(branches: &str) -> String {
    format!(
        "
TYPE Color : (Red, Green, Blue); END_TYPE
FUNCTION_BLOCK FB_Example
VAR
    c : Color;
    s : S;
    fb : FB_Other;
    n : INT;
END_VAR
CASE c OF
{branches}
ELSE
    n := 3;
END_CASE;
END_FUNCTION_BLOCK"
    )
}

// The next label of an empty branch may be a dotted enumerated value. Its
// `.` must not be taken for the start of a statement in the empty branch.
#[rstest]
#[case::dotted_label("Color.Red : (* none *)\nColor.Green : n := 2;", &[1, 1])]
#[case::library_prefixed_label(
    "Lib.Color.Red : (* none *)\nLib.Color.Green : n := 2;",
    &[1, 1]
)]
#[case::dotted_label_list(
    "Color.Red : (* none *)\nColor.Green, Color.Blue : n := 2;",
    &[1, 2]
)]
#[case::consecutive_empty_dotted_labels(
    "Color.Red : (* none *)\nColor.Green : (* none *)\nColor.Blue : n := 2;",
    &[1, 1, 1]
)]
#[case::subrange_label("1 : (* none *)\n1..5 : n := 2;", &[1, 1])]
fn parse_when_case_branch_empty_and_next_label_has_shape_then_branch_empty(
    #[case] branches: &str,
    #[case] selector_counts: &[usize],
) {
    let library = parse_program(
        &enum_case_source(branches),
        &FileId::default(),
        &with_missing_semicolon_flag(),
    )
    .unwrap();
    let case = extract_case(&library);
    let counts: Vec<usize> = case
        .statement_groups
        .iter()
        .map(|g| g.selectors.len())
        .collect();
    assert_eq!(counts, selector_counts);
    let (last, empty) = case.statement_groups.split_last().unwrap();
    assert!(empty.iter().all(|g| g.statements.is_empty()));
    assert_eq!(last.statements.len(), 1);
}

#[test]
fn parse_when_case_branch_empty_and_next_label_dotted_then_label_is_dotted_value() {
    let library = parse_program(
        &enum_case_source("Color.Red : (* none *)\nColor.Green : n := 2;"),
        &FileId::default(),
        &with_missing_semicolon_flag(),
    )
    .unwrap();
    let case = extract_case(&library);
    let selector = &case.statement_groups[1].selectors[0];
    let value = cast!(selector, CaseSelectionKind::EnumeratedValue);
    assert!(value.dotted);
    assert_eq!(value.value, Id::from("Green"));
}

// A statement that starts with a dotted name is still a statement.
#[rstest]
#[case::assignment_to_member("Color.Red : s.a := 1;\nColor.Green : n := 2;")]
#[case::method_call("Color.Red : fb.M();\nColor.Green : n := 2;")]
#[case::dereferenced_member("Color.Red : s.p^ := 1;\nColor.Green : n := 2;")]
fn parse_when_case_branch_starts_with_dotted_name_then_statement(#[case] branches: &str) {
    let library = parse_program(
        &enum_case_source(branches),
        &FileId::default(),
        &with_missing_semicolon_flag(),
    )
    .unwrap();
    let case = extract_case(&library);
    assert_eq!(case.statement_groups.len(), 2);
    assert_eq!(case.statement_groups[0].statements.len(), 1);
}

#[test]
fn parse_when_case_branch_empty_before_dotted_label_and_flag_not_set_then_err() {
    let result = parse_program(
        &enum_case_source("Color.Red : (* none *)\nColor.Green : n := 2;"),
        &FileId::default(),
        &CompilerOptions::default(),
    );
    assert!(result.is_err());
}

#[test]
fn parse_when_case_branch_has_statement_then_regression_ok() {
    // Regression: an ordinary populated CASE branch must be unaffected.
    let source = "
FUNCTION_BLOCK FB_Example
VAR
    x : INT;
    y : INT;
END_VAR
CASE x OF
    1: y := 1;
    5: y := 2;
END_CASE;
END_FUNCTION_BLOCK";
    let library = parse_program(source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let case = extract_case(&library);
    assert_eq!(case.statement_groups.len(), 2);
    assert_eq!(case.statement_groups[1].statements.len(), 1);
}

// -----------------------------------------------------------------
// Hex/binary/octal bit-string literals as CASE labels. Parsing is
// dialect-agnostic: the parser always produces a
// CaseSelectionKind::BitStringLiteral for these; the
// --allow-radix-case-labels flag is enforced later, by the
// analyzer (see rule_case_radix_label).
// -----------------------------------------------------------------

#[test]
fn parse_when_case_label_is_hex_and_binary_literal_then_parses_as_bit_string_literal() {
    // The real motivating shape. An integer selector keeps everything but
    // the label form standard-conformant.
    let source = "
FUNCTION_BLOCK FB_Example
VAR
    x : DINT;
    y : INT;
END_VAR
CASE x OF
    16#D012: y := 1;
    2#1010: y := 2;
END_CASE;
END_FUNCTION_BLOCK";
    let library = parse_program(source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let case = extract_case(&library);
    assert_eq!(case.statement_groups.len(), 2);

    let hex_selector = &case.statement_groups[0].selectors[0];
    let hex_lit = cast!(hex_selector, CaseSelectionKind::BitStringLiteral);
    assert_eq!(hex_lit.value.value, 0xD012);

    let bin_selector = &case.statement_groups[1].selectors[0];
    let bin_lit = cast!(bin_selector, CaseSelectionKind::BitStringLiteral);
    assert_eq!(bin_lit.value.value, 0b1010);
}

#[test]
fn parse_when_case_label_is_octal_literal_then_parses_as_bit_string_literal() {
    let source = "
FUNCTION_BLOCK FB_Example
VAR
    x : DINT;
    y : INT;
END_VAR
CASE x OF
    8#17: y := 1;
END_CASE;
END_FUNCTION_BLOCK";
    let library = parse_program(source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let case = extract_case(&library);
    let selector = &case.statement_groups[0].selectors[0];
    let lit = cast!(selector, CaseSelectionKind::BitStringLiteral);
    assert_eq!(lit.value.value, 0o17);
}

#[test]
fn parse_when_case_label_is_plain_decimal_then_regression_still_signed_integer() {
    // Regression: a plain decimal label must not be shadowed by the
    // new BitStringLiteral alternative.
    let source = "
FUNCTION_BLOCK FB_Example
VAR
    x : INT;
    y : INT;
END_VAR
CASE x OF
    5: y := 1;
END_CASE;
END_FUNCTION_BLOCK";
    let library = parse_program(source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let case = extract_case(&library);
    let selector = &case.statement_groups[0].selectors[0];
    assert!(matches!(selector, CaseSelectionKind::SignedInteger(_)));
}

/// A radix label carries the position of the token that spelled it, so a
/// diagnostic about the label points at it rather than at the start of the
/// file.
#[rstest::rstest]
#[case::hex("16#D012")]
#[case::binary("2#1010")]
#[case::octal("8#17")]
fn parse_when_case_label_is_radix_literal_then_span_covers_literal(#[case] label: &str) {
    let source = format!(
        "
FUNCTION_BLOCK FB_Example
VAR
    x : DINT;
    y : INT;
END_VAR
CASE x OF
    {label}: y := 1;
END_CASE;
END_FUNCTION_BLOCK"
    );
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let case = extract_case(&library);
    let selector = &case.statement_groups[0].selectors[0];
    let lit = cast!(selector, CaseSelectionKind::BitStringLiteral);

    let start = source.find(label).unwrap();
    assert_eq!(lit.value.span.start, start);
    assert_eq!(lit.value.span.end, start + label.len());
}
