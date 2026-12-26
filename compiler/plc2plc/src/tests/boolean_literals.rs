//! The spellings of a Boolean literal.

use super::common::*;

/// `BOOL#1` and `BOOL#0` render as the keyword they are another spelling of.
#[rstest::rstest]
#[case::one("BOOL#1", "BOOL#TRUE")]
#[case::zero("BOOL#0", "BOOL#FALSE")]
fn write_to_string_when_bool_prefix_on_digit_then_renders_keyword(
    #[case] literal: &str,
    #[case] expected: &str,
) {
    let source = format!(
        "PROGRAM main\nVAR\n  x : BOOL := {literal};\nEND_VAR\n  x := {literal};\nEND_PROGRAM"
    );

    let rendered = assert_round_trips(&source, &CompilerOptions::default());

    assert_eq!(rendered.matches(expected).count(), 2, "{rendered}");
}
