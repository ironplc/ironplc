//! Tests for reconstructing Structured Text from a TwinCAT object.

use super::*;
use rstest::rstest;

#[test]
fn closing_keyword_when_program_then_returns_end_program() {
    assert_eq!(closing_keyword("PROGRAM MAIN\nVAR\nEND_VAR"), "END_PROGRAM");
}

#[test]
fn closing_keyword_when_function_block_then_returns_end_function_block() {
    assert_eq!(
        closing_keyword("FUNCTION_BLOCK FB_Test\nVAR\nEND_VAR"),
        "END_FUNCTION_BLOCK"
    );
}

#[test]
fn closing_keyword_when_function_then_returns_end_function() {
    assert_eq!(
        closing_keyword("FUNCTION MyFunc : INT\nVAR\nEND_VAR"),
        "END_FUNCTION"
    );
}

#[test]
fn closing_keyword_when_interface_then_returns_end_interface() {
    assert_eq!(closing_keyword("INTERFACE I_Drivable"), "END_INTERFACE");
}

#[test]
fn closing_keyword_when_unknown_keyword_then_returns_empty() {
    // Unknown POU type — fallback returns empty string
    assert_eq!(closing_keyword("UNKNOWN_TYPE Something"), "");
}

#[test]
fn closing_keyword_when_leading_whitespace_then_still_detects() {
    assert_eq!(
        closing_keyword("  PROGRAM MAIN\nVAR\nEND_VAR"),
        "END_PROGRAM"
    );
}

#[test]
fn closing_keyword_when_leading_line_comment_then_still_detects() {
    assert_eq!(
        closing_keyword("// header\n//\nFUNCTION_BLOCK FB_Test\nVAR\nEND_VAR"),
        "END_FUNCTION_BLOCK"
    );
}

#[test]
fn closing_keyword_when_leading_block_comments_then_still_detects() {
    assert_eq!(
        closing_keyword("(* header\n  *)\n/* more */ FUNCTION MyFunc : INT"),
        "END_FUNCTION"
    );
}

#[test]
fn closing_keyword_when_leading_pragma_then_still_detects() {
    assert_eq!(
        closing_keyword("{attribute 'hide'}\n// comment\nPROGRAM MAIN"),
        "END_PROGRAM"
    );
}

#[test]
fn closing_keyword_when_comment_contains_keyword_then_detects_keyword_after_it() {
    assert_eq!(
        closing_keyword("(* FUNCTION_BLOCK *) INTERFACE I_Drivable"),
        "END_INTERFACE"
    );
}

#[test]
fn closing_keyword_when_unterminated_comment_then_returns_empty() {
    assert_eq!(closing_keyword("(* never closed FUNCTION_BLOCK FB"), "");
}

#[test]
fn closing_keyword_when_only_line_comment_then_returns_empty() {
    assert_eq!(closing_keyword("// FUNCTION_BLOCK FB"), "");
}

/// The text of the root element of `xml`.
fn root_text(xml: &str) -> CombinedText {
    let document = roxmltree::Document::parse(xml).unwrap();
    cdata_text(&document.root_element())
}

/// `ab` at XML offset 12, a newline, `cd` at XML offset 12 of another document
/// and a closing keyword — the layout `parse_pou` builds for a POU that has an
/// implementation. The second document is indented so its text is at 32.
fn declaration_and_implementation() -> CombinedText {
    let mut combined = root_text("<D><![CDATA[ab]]></D>");
    combined.push_synthetic("\n");
    combined.push_cdata(root_text(&format!(
        "{}<S><![CDATA[cd]]></S>",
        " ".repeat(20)
    )));
    combined.push_synthetic("\nEND_FUNCTION");
    combined
}

#[rstest]
#[case::in_declaration(0, 2, 12..14)]
#[case::in_implementation(3, 5, 32..34)]
#[case::from_declaration_to_implementation(1, 4, 13..33)]
#[case::newline_between_them(2, 3, 14..14)]
#[case::closing_keyword(6, 18, 34..34)]
#[case::from_implementation_to_closing_keyword(4, 18, 33..34)]
#[case::empty_at_end_of_text(18, 18, 34..34)]
#[case::past_end_of_text(40, 50, 34..34)]
fn xml_span_when_text_is_combined_then_synthetic_text_is_at_end_of_text_before_it(
    #[case] start: usize,
    #[case] end: usize,
    #[case] expected: Range<usize>,
) {
    let combined = declaration_and_implementation();

    assert_eq!(combined.text, "ab\ncd\nEND_FUNCTION");
    assert_eq!(combined.xml_span(start, end), expected);
}

#[test]
fn xml_span_when_no_text_from_xml_then_start_of_document() {
    let mut combined = root_text("<D/>");
    combined.push_synthetic("\n");

    assert_eq!(combined.xml_span(0, 0), 0..0);
    assert_eq!(combined.xml_span(0, 1), 0..0);
    assert_eq!(combined.xml_span(42, 42), 0..0);
}

/// The text is `b[1]]>5`. The first section holds `b[1]]` at XML offset 13 and
/// the second one holds `>5` after the 12 bytes of markers.
#[rstest]
#[case::ends_at_split(3, 5, 16..18)]
#[case::starts_at_split(5, 6, 30..31)]
#[case::crosses_split(3, 6, 16..31)]
#[case::empty_at_split(5, 5, 30..30)]
fn xml_span_when_cdata_is_split_then_excludes_markers_outside_the_span(
    #[case] start: usize,
    #[case] end: usize,
    #[case] expected: Range<usize>,
) {
    let combined = root_text("<ST><![CDATA[b[1]]]]><![CDATA[>5]]></ST>");

    assert_eq!(combined.text, "b[1]]>5");
    assert_eq!(combined.xml_span(start, end), expected);
}

/// Each case lists, for each character of the decoded text, what the document
/// holds for it.
#[rstest]
#[case::cdata("<![CDATA[ab]]>", &["a", "b"])]
#[case::cdata_crlf("<![CDATA[a\r\n\r\nb\r\n]]>", &["a", "\r\n", "\r\n", "b", "\r\n"])]
#[case::cdata_lone_cr("<![CDATA[a\rb\r]]>", &["a", "\r", "b", "\r"])]
#[case::cdata_ampersand("<![CDATA[&lt;]]>", &["&", "l", "t", ";"])]
#[case::cdata_split("<![CDATA[]]]]><![CDATA[>a]]>", &["]", "]", ">", "a"])]
#[case::cdata_split_at_line_end("<![CDATA[a\r\n]]><![CDATA[\r\nb]]>", &["a", "\r\n", "\r\n", "b"])]
#[case::cdata_empty_sections("<![CDATA[]]><![CDATA[a]]><![CDATA[]]><![CDATA[b]]>", &["a", "b"])]
#[case::text("ab", &["a", "b"])]
#[case::text_crlf("a\r\nb\r\n", &["a", "\r\n", "b", "\r\n"])]
#[case::text_references("&lt;a&#98;&#x63;&amp;", &["&lt;", "a", "&#98;", "&#x63;", "&amp;"])]
#[case::text_cr_beside_reference("a\r&lt;\r\n&#13;\nb", &["a", "\r", "&lt;", "\r\n", "&#13;", "\n", "b"])]
#[case::text_around_cdata(" &lt;<![CDATA[a]]>\r\n", &[" ", "&lt;", "a", "\r\n"])]
#[case::non_ascii("\u{e9}&#233;<![CDATA[\u{6b04}]]>", &["\u{e9}", "&#233;", "\u{6b04}"])]
fn cdata_text_when_document_is_encoded_then_maps_each_character_to_its_source(
    #[case] content: &str,
    #[case] expected: &[&str],
) {
    let xml = format!("<ST>{content}</ST>");

    let combined = root_text(&xml);

    let sources: Vec<&str> = combined
        .text
        .char_indices()
        .map(|(pos, character)| combined.xml_span(pos, pos + character.len_utf8()))
        .map(|source| &xml[source])
        .collect();
    assert_eq!(sources, expected);
}
