//! A CASE whose ELSE body has no statement (`--allow-missing-semicolon`).

use super::common::*;

fn fb_source(body: &str) -> String {
    format!(
        "
FUNCTION_BLOCK FB_Example
VAR
    x : INT;
    y : INT;
    b : BOOL;
END_VAR
{body}
END_FUNCTION_BLOCK"
    )
}

#[rstest]
#[case::comment("ELSE\n    (* None *)\nEND_CASE;")]
#[case::c_style_comment("ELSE\n    // None\nEND_CASE;")]
#[case::nothing("ELSE END_CASE;")]
#[case::no_semicolon_after_end_case("ELSE\nEND_CASE")]
fn parse_when_case_else_empty_and_flag_set_then_else_body_empty(#[case] tail: &str) {
    let source = fb_source(&format!("CASE x OF\n    1: y := 1;\n{tail}"));
    let options = CompilerOptions {
        allow_c_style_comments: true,
        ..with_missing_semicolon_flag()
    };
    let library = parse_program(&source, &FileId::default(), &options).unwrap();
    let case = extract_case(&library);
    assert_eq!(case.statement_groups.len(), 1);
    assert_eq!(case.statement_groups[0].statements.len(), 1);
    assert!(case.else_body.is_empty());
}

#[test]
fn parse_when_case_branch_and_else_both_empty_then_both_empty() {
    let source = fb_source("CASE x OF\n    1: y := 1;\n    5:\nELSE\nEND_CASE;");
    let library =
        parse_program(&source, &FileId::default(), &with_missing_semicolon_flag()).unwrap();
    let case = extract_case(&library);
    assert_eq!(case.statement_groups.len(), 2);
    assert!(case.statement_groups[1].statements.is_empty());
    assert!(case.else_body.is_empty());
}

#[test]
fn parse_when_if_else_inside_case_branch_then_else_belongs_to_if() {
    // The IF's ELSE (and the END_IF without its `;`) is not the CASE's.
    let source = fb_source(
        "CASE x OF
    1: IF b THEN y := 1; ELSE y := 2; END_IF
ELSE
    (* None *)
END_CASE;",
    );
    let library =
        parse_program(&source, &FileId::default(), &with_missing_semicolon_flag()).unwrap();
    let case = extract_case(&library);
    let if_stmt = cast!(&case.statement_groups[0].statements[0], StmtKind::If);
    assert_eq!(if_stmt.else_body.len(), 1);
    assert!(case.else_body.is_empty());
}

#[test]
fn parse_when_case_inside_if_else_has_empty_else_then_ok() {
    let source = fb_source(
        "CASE x OF
    1: IF b THEN y := 1; ELSE
        CASE y OF 2: y := 3; ELSE END_CASE
    END_IF
ELSE
    y := 4;
END_CASE;",
    );
    let library =
        parse_program(&source, &FileId::default(), &with_missing_semicolon_flag()).unwrap();
    let case = extract_case(&library);
    let if_stmt = cast!(&case.statement_groups[0].statements[0], StmtKind::If);
    let inner = cast!(&if_stmt.else_body[0], StmtKind::Case);
    assert!(inner.else_body.is_empty());
    assert_eq!(case.else_body.len(), 1);
}

#[test]
fn parse_when_case_else_empty_and_flag_not_set_then_err() {
    // Strict IEC 61131-3 only allows an explicit empty statement, `ELSE ;`.
    let source = fb_source("CASE x OF\n    1: y := 1;\nELSE\n    (* None *)\nEND_CASE;");
    assert!(parse_program(&source, &FileId::default(), &CompilerOptions::default()).is_err());
}
