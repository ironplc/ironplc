//! Tests that positions in Structured Text point at that text in the XML file,
//! however the file writes it: with CRLF line endings, as references such as
//! `&lt;`, or split over several CDATA sections.
//!
//! Every line ending is written out (`\n`, `\r\n`), so that a checkout which
//! converts line endings cannot change what is tested.

use super::tests::{collect_spans, opts_with_fb_inheritance, test_file_id};
use super::*;
use rstest::rstest;
use std::collections::BTreeSet;

/// A function block with a method. Several lines precede each `...Target`
/// within its CDATA section.
const POU: &[&str] = &[
    r#"<?xml version="1.0" encoding="utf-8"?>"#,
    r#"<TcPlcObject Version="1.1.0.1">"#,
    r#"  <POU Name="FB_Test" Id="{00000000-0000-0000-0000-000000000000}">"#,
    "    <Declaration><![CDATA[FUNCTION_BLOCK FB_Test",
    "VAR",
    "  count : INT;",
    "  declTarget : INT;",
    "END_VAR]]></Declaration>",
    "    <Implementation>",
    "      <ST><![CDATA[count := 1;",
    "count := 2;",
    "count := bodyTarget;]]></ST>",
    "    </Implementation>",
    r#"    <Method Name="Add" Id="{00000000-0000-0000-0000-000000000001}">"#,
    "      <Declaration><![CDATA[METHOD Add : INT",
    "VAR_INPUT",
    "  methodDeclTarget : INT;",
    "END_VAR]]></Declaration>",
    "      <Implementation>",
    "        <ST><![CDATA[count := 1;",
    "count := 2;",
    "count := methodTarget;]]></ST>",
    "      </Implementation>",
    "    </Method>",
    "  </POU>",
    "</TcPlcObject>",
];

const GVL: &[&str] = &[
    r#"<?xml version="1.0" encoding="utf-8"?>"#,
    r#"<TcPlcObject Version="1.1.0.1">"#,
    r#"  <GVL Name="GVL_Main" Id="{00000000-0000-0000-0000-000000000000}">"#,
    "    <Declaration><![CDATA[VAR_GLOBAL",
    "  gCounter : INT;",
    "  gvlTarget : INT;",
    "END_VAR]]></Declaration>",
    "  </GVL>",
    "</TcPlcObject>",
];

const DUT: &[&str] = &[
    r#"<?xml version="1.0" encoding="utf-8"?>"#,
    r#"<TcPlcObject Version="1.1.0.1">"#,
    r#"  <DUT Name="ST_Point" Id="{00000000-0000-0000-0000-000000000000}">"#,
    "    <Declaration><![CDATA[TYPE ST_Point : STRUCT",
    "  x : INT;",
    "  dutTarget : INT;",
    "END_STRUCT;",
    "END_TYPE]]></Declaration>",
    "  </DUT>",
    "</TcPlcObject>",
];

/// A function with the given `<ST>` element, written as given.
fn function(st: &str) -> String {
    [
        r#"<?xml version="1.0" encoding="utf-8"?>"#,
        r#"<TcPlcObject Version="1.1.0.1">"#,
        r#"  <POU Name="F" Id="{00000000-0000-0000-0000-000000000000}">"#,
        "    <Declaration><![CDATA[FUNCTION F : INT]]></Declaration>",
        "    <Implementation>",
        &format!("      {st}"),
        "    </Implementation>",
        "  </POU>",
        "</TcPlcObject>",
    ]
    .join("\n")
}

fn parse_xml(xml: &str) -> Result<Library, Diagnostic> {
    parse(xml, &test_file_id(), &opts_with_fb_inheritance())
}

/// The 1-based line and column of a byte offset, as an editor shows them.
fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset];
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    (
        before.matches('\n').count() + 1,
        before[line_start..].chars().count() + 1,
    )
}

/// Every distinct line and column where a span in the file has `name` as its
/// text. A name and the expression that is only that name have one each.
fn positions_of(xml: &str, name: &str) -> BTreeSet<(usize, usize)> {
    collect_spans(parse_xml(xml).unwrap())
        .iter()
        .filter(|span| xml.get(span.start..span.end) == Some(name))
        .map(|span| line_and_column(xml, span.start))
        .collect()
}

/// The start and end of every span in the file, each as a line and column.
fn all_positions(xml: &str) -> Vec<((usize, usize), (usize, usize))> {
    collect_spans(parse_xml(xml).unwrap())
        .iter()
        .map(|span| {
            (
                line_and_column(xml, span.start),
                line_and_column(xml, span.end),
            )
        })
        .collect()
}

/// The line and column where the file's syntax error starts, and the text that
/// it marks.
fn syntax_error(xml: &str) -> ((usize, usize), &str) {
    let diagnostic = parse_xml(xml).unwrap_err();
    assert_eq!(diagnostic.code, Problem::SyntaxError.code());
    let location = diagnostic.primary.location;
    (
        line_and_column(xml, location.start),
        &xml[location.start..location.end],
    )
}

#[rstest]
#[case::declaration(POU, "declTarget", (7, 3))]
#[case::pou_body(POU, "bodyTarget", (12, 10))]
#[case::method_declaration(POU, "methodDeclTarget", (17, 3))]
#[case::method_body(POU, "methodTarget", (22, 10))]
#[case::gvl(GVL, "gvlTarget", (6, 3))]
#[case::dut(DUT, "dutTarget", (6, 3))]
fn parse_when_lf_or_crlf_then_name_has_same_line_and_column(
    #[case] lines: &[&str],
    #[case] name: &str,
    #[case] expected: (usize, usize),
    #[values("\n", "\r\n")] line_ending: &str,
) {
    let xml = lines.join(line_ending);

    assert_eq!(positions_of(&xml, name), BTreeSet::from([expected]));
}

#[rstest]
#[case::pou(POU)]
#[case::gvl(GVL)]
#[case::dut(DUT)]
fn parse_when_crlf_then_every_span_has_line_and_column_of_lf(#[case] lines: &[&str]) {
    let lf = all_positions(&lines.join("\n"));
    let crlf = all_positions(&lines.join("\r\n"));

    assert!(!lf.is_empty());
    assert_eq!(crlf, lf);
}

/// Each case replaces a target with `;`, where a name has to be.
#[rstest]
#[case::declaration(POU, "declTarget : INT;", (7, 3))]
#[case::pou_body(POU, "bodyTarget;", (12, 10))]
#[case::method_body(POU, "methodTarget;", (22, 10))]
#[case::gvl(GVL, "gvlTarget : INT;", (6, 3))]
#[case::dut(DUT, "dutTarget : INT;", (6, 3))]
fn parse_when_lf_or_crlf_and_syntax_error_then_same_line_and_column(
    #[case] lines: &[&str],
    #[case] target: &str,
    #[case] expected: (usize, usize),
    #[values("\n", "\r\n")] line_ending: &str,
) {
    let xml = lines.join(line_ending).replace(target, ";");

    assert_eq!(syntax_error(&xml), (expected, ";"));
}

/// Each case is an `<ST>` element, which starts at line 6, column 7.
#[rstest]
#[case::split_cdata("<ST><![CDATA[x := a[b[1]]]]><![CDATA[>target;]]></ST>", (6, 45))]
#[case::split_cdata_with_crlf(
    "<ST><![CDATA[x := a[b[1]]]]><![CDATA[>5;\r\ny := 1;\r\nx := target;]]></ST>",
    (8, 6)
)]
#[case::entity("<ST>x := 1 &lt; target;</ST>", (6, 23))]
#[case::several_entities("<ST>x := 1 &lt;&gt; 2;\ny := b &amp; target;</ST>", (7, 14))]
#[case::numeric_references("<ST>x := 1 &#60;&#62; target;</ST>", (6, 29))]
#[case::plain_text_with_lf("<ST>x := 1;\nx := target;</ST>", (7, 6))]
#[case::plain_text_with_crlf("<ST>x := 1;\r\ny := 1;\r\nx := target;</ST>", (8, 6))]
#[case::entity_after_crlf("<ST>x := 1;\r\nx := 1 &lt; target;</ST>", (7, 13))]
#[case::ampersand_in_cdata("<ST><![CDATA[(* &lt; *) x := target;]]></ST>", (6, 36))]
#[case::non_ascii("<ST><![CDATA[(* \u{e9}\u{6b04} *) x := target;]]></ST>", (6, 34))]
#[case::non_ascii_with_crlf(
    "<ST><![CDATA[(* \u{e9} *)\r\n(* \u{6b04} *) x := target;]]></ST>",
    (7, 14)
)]
#[case::white_space_around_cdata("<ST>\r\n  <![CDATA[x := target;]]>\r\n</ST>", (7, 17))]
fn parse_when_st_is_encoded_then_name_has_line_and_column_in_file(
    #[case] st: &str,
    #[case] expected: (usize, usize),
) {
    let xml = function(st);

    assert_eq!(positions_of(&xml, "target"), BTreeSet::from([expected]));
}

#[test]
fn parse_when_syntax_error_starts_second_cdata_section_then_points_after_the_markers() {
    let xml = function("<ST><![CDATA[a[b[1]]]]><![CDATA[>5;]]></ST>");

    assert_eq!(syntax_error(&xml), ((6, 39), ">"));
}

#[test]
fn parse_when_utf8_bom_and_crlf_then_name_points_into_file() {
    let xml = format!("\u{feff}{}", POU.join("\r\n"));

    assert_eq!(positions_of(&xml, "bodyTarget"), BTreeSet::from([(12, 10)]));
}

/// The error is the reconstructed `END_FUNCTION`, which the file does not hold.
#[rstest]
#[case::empty_cdata("<ST><![CDATA[]]></ST>", (6, 20))]
#[case::no_text_then_end_of_declaration("<ST/>", (4, 43))]
fn parse_when_body_is_empty_and_syntax_error_after_it_then_points_at_nearest_text(
    #[case] st: &str,
    #[case] expected: (usize, usize),
) {
    let xml = function(st);

    assert_eq!(syntax_error(&xml), (expected, ""));
}
