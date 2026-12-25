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

/// A declaration of 50 bytes at XML offset 100, then a newline, then an
/// implementation at XML offset 200 — the layout `parse_pou` builds for a
/// POU that has an implementation.
fn declaration_and_implementation_offsets() -> CdataOffsets {
    CdataOffsets {
        segments: vec![
            CdataSegment {
                combined_start: 0,
                len: 50,
                xml_start: 100,
            },
            CdataSegment {
                combined_start: 51,
                len: 20,
                xml_start: 200,
            },
        ],
    }
}

#[test]
fn adjust_byte_offset_when_pos_in_implementation_then_adjusts_correctly() {
    let offsets = declaration_and_implementation_offsets();

    // Position 0 is in declaration: 0 + 100 = 100
    assert_eq!(adjust_byte_offset(&offsets, 0), 100);

    // Position 50 (= declaration length) is in declaration: 50 + 100 = 150
    assert_eq!(adjust_byte_offset(&offsets, 50), 150);

    // Position 52 is in implementation: (52 - 51) + 200 = 201
    assert_eq!(adjust_byte_offset(&offsets, 52), 201);
}

#[test]
fn adjust_byte_offset_when_pos_past_last_segment_then_points_to_its_end() {
    let offsets = declaration_and_implementation_offsets();

    // Position 90 is in the synthetic closing keyword, past every
    // segment: it maps to the end of the implementation.
    assert_eq!(adjust_byte_offset(&offsets, 90), 220);
}

#[test]
fn adjust_byte_offset_when_no_implementation_and_pos_past_declaration_then_points_to_end() {
    let offsets = CdataOffsets {
        segments: vec![CdataSegment {
            combined_start: 0,
            len: 50,
            xml_start: 100,
        }],
    };

    // Position beyond the declaration with no implementation: returns the
    // end of the declaration.
    assert_eq!(adjust_byte_offset(&offsets, 60), 150);
}

#[test]
fn adjust_byte_offset_when_no_segments_then_returns_zero() {
    let offsets = CdataOffsets { segments: vec![] };

    assert_eq!(adjust_byte_offset(&offsets, 0), 0);
    assert_eq!(adjust_byte_offset(&offsets, 42), 0);
}

/// Text in two CDATA sections, the second of which continues the first: the
/// markers between them are the 12 bytes at XML offset 107.
fn split_cdata_offsets() -> CdataOffsets {
    CdataOffsets {
        segments: vec![
            CdataSegment {
                combined_start: 0,
                len: 7,
                xml_start: 100,
            },
            CdataSegment {
                combined_start: 7,
                len: 5,
                xml_start: 119,
            },
        ],
    }
}

#[rstest]
#[case::ends_at_split(5, 7, (105, 107))]
#[case::starts_at_split(7, 8, (119, 120))]
#[case::crosses_split(5, 8, (105, 120))]
#[case::empty_at_split(7, 7, (119, 119))]
fn adjust_span_when_cdata_is_split_then_excludes_markers_outside_the_span(
    #[case] start: usize,
    #[case] end: usize,
    #[case] expected: (usize, usize),
) {
    assert_eq!(adjust_span(&split_cdata_offsets(), start, end), expected);
}

#[test]
fn adjust_span_when_in_synthetic_text_then_empty_at_end_of_preceding_segment() {
    let offsets = declaration_and_implementation_offsets();

    assert_eq!(adjust_span(&offsets, 72, 90), (220, 220));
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
    let document = roxmltree::Document::parse(&xml).unwrap();

    let (text, offsets) = cdata_text(&document.root_element()).finish();

    let sources: Vec<&str> = text
        .char_indices()
        .map(|(pos, character)| adjust_span(&offsets, pos, pos + character.len_utf8()))
        .map(|(start, end)| &xml[start..end])
        .collect();
    assert_eq!(sources, expected);
}
