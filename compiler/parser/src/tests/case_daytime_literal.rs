//! Time-of-day and date-and-time literals inside a CASE
//! (`--allow-missing-semicolon`). The colons of the literal are not the
//! colons that end a case label.

use super::common::*;

fn parse_case(body: &str) -> Case {
    let source = format!(
        "
FUNCTION_BLOCK FB_Example
VAR
    x : INT;
    y : INT;
    t : TOD;
END_VAR
{body}
END_FUNCTION_BLOCK"
    );
    // Edition 3 has the long types (`LTOD`, `LDT`).
    let options = CompilerOptions {
        allow_missing_semicolon: true,
        ..CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3)
    };
    let result = parse_program(&source, &FileId::default(), &options);
    assert!(result.is_ok(), "Parse failed: {:?}", result.err());
    extract_case(&result.unwrap())
}

/// The number of statements in each branch, in order.
fn branch_lengths(case: &Case) -> Vec<usize> {
    case.statement_groups
        .iter()
        .map(|g| g.statements.len())
        .collect()
}

#[rstest]
#[case::tod("TOD#12:00:00")]
#[case::tod_lower_case("tod#12:00:00")]
#[case::tod_fraction("TOD#12:00:00.250")]
#[case::time_of_day("TIME_OF_DAY#12:00:00")]
#[case::ltod("LTOD#12:00:00")]
#[case::ltod_fraction("LTOD#12:00:00.123456789")]
#[case::ltime_of_day("LTIME_OF_DAY#12:00:00")]
#[case::dt("DT#2024-01-02-12:00:00")]
#[case::dt_fraction("DT#2024-01-02-12:00:00.25")]
#[case::date_and_time("DATE_AND_TIME#2024-01-02-12:00:00")]
#[case::ldt("LDT#2024-01-02-12:00:00")]
#[case::ldt_fraction("LDT#2024-01-02-12:00:00.123456789")]
#[case::ldate_and_time("LDATE_AND_TIME#2024-01-02-12:00:00")]
fn parse_when_case_branch_has_daytime_literal_then_colons_are_not_labels(#[case] literal: &str) {
    let case = parse_case(&format!(
        "CASE x OF
    1: t := {literal};
    2: y := 1; t := {literal};
    3: IF t >= {literal} THEN y := 2; END_IF
    4: y := 3;
END_CASE;"
    ));
    assert_eq!(branch_lengths(&case), vec![1, 2, 1, 1]);
}

#[test]
fn parse_when_daytime_literal_next_to_empty_branches_then_only_those_are_empty() {
    let case = parse_case(
        "CASE x OF
    1:
    2: t := TOD#12:00:00;
    3:
    Color#Green: t := TOD#13:00:00.5;
    5:
ELSE
END_CASE;",
    );
    assert_eq!(branch_lengths(&case), vec![0, 1, 0, 1, 0]);
    assert!(case.else_body.is_empty());
}

#[test]
fn parse_when_daytime_literal_in_nested_case_then_branches_of_both_kept() {
    let case = parse_case(
        "CASE x OF
    1:
        CASE y OF
            1:
            2: t := TOD#12:00:00;
        END_CASE
        t := DT#2024-01-02-12:00:00;
    2: y := 1;
ELSE
    t := TOD#14:00:00;
END_CASE;",
    );
    assert_eq!(branch_lengths(&case), vec![2, 1]);
    assert_eq!(case.else_body.len(), 1);
    let inner = cast!(&case.statement_groups[0].statements[0], StmtKind::Case);
    assert_eq!(branch_lengths(inner), vec![0, 1]);
}

#[test]
fn parse_when_daytime_literal_in_case_selector_then_first_label_kept() {
    let case = parse_case(
        "CASE SEL(t > TOD#12:00:00, 1, 2) OF
    1:
    2: y := 1;
END_CASE;",
    );
    assert_eq!(branch_lengths(&case), vec![0, 1]);
}
