//! Validation rule: reject a time-of-day or date-and-time literal that leaves
//! out the seconds (`TOD#12:30`, `DT#2000-01-01-00:00`) unless the
//! `allow_time_of_day_without_seconds` flag is set. IEC 61131-3 requires the
//! seconds (`day_hour ':' day_minute ':' day_second`); TwinCAT and CODESYS
//! accept the literal without them.
//!
//! The grammar reads the seconds as optional, so this rule finds the
//! literals the grammar would read without them: a `TOD`, `LTOD`, `DT` or
//! `LDT` prefix and `#`, then the adjacent number, `-` and `:` tokens of the
//! literal. A `:` counts as part of the time only when a number follows it
//! directly, as the grammar requires, so the `:` that ends a CASE label
//! (`TOD#12:30:00:`) is not counted. Seconds written after a gap
//! (`TOD#12:30 :00`) are a syntax error, not a literal without seconds, so
//! they are left to the parser to report.

use dsl::diagnostic::{Diagnostic, Label};
use ironplc_problems::Problem;

use crate::{
    options::CompilerOptions,
    token::{Token, TokenType},
};

fn is_daytime_prefix(tok: &Token) -> bool {
    matches!(
        tok.token_type,
        TokenType::TimeOfDay | TokenType::Ltod | TokenType::DateAndTime | TokenType::Ldt
    )
}

fn is_number(tok: &Token) -> bool {
    matches!(tok.token_type, TokenType::Digits | TokenType::FixedPoint)
}

fn is_literal_token(tok: &Token) -> bool {
    is_number(tok) || matches!(tok.token_type, TokenType::Colon | TokenType::Minus)
}

/// The number of `:` in `literal` that the grammar reads as part of a time:
/// each one directly followed by a number.
fn time_colons(literal: &[Token]) -> usize {
    literal
        .windows(2)
        .filter(|pair| pair[0].token_type == TokenType::Colon && is_number(&pair[1]))
        .count()
}

fn is_trivia(tok: &Token) -> bool {
    matches!(
        tok.token_type,
        TokenType::Whitespace | TokenType::Newline | TokenType::Comment
    )
}

/// Whether seconds follow `literal` after a gap: once whitespace and comments
/// are skipped, `rest` (the tokens after it) holds the `:` and number of the
/// seconds, or the number alone when `literal` already ends with the `:`.
fn seconds_follow_after_gap(literal: &[Token], rest: &[Token]) -> bool {
    let mut significant = rest.iter().filter(|t| !is_trivia(t)).peekable();
    let ends_with_colon = literal
        .last()
        .is_some_and(|t| t.token_type == TokenType::Colon);
    if !ends_with_colon
        && significant
            .next_if(|t| t.token_type == TokenType::Colon)
            .is_none()
    {
        return false;
    }
    significant.next().is_some_and(is_number)
}

pub fn apply(tokens: &[Token], options: &CompilerOptions) -> Result<(), Vec<Diagnostic>> {
    if options.allow_time_of_day_without_seconds {
        return Ok(());
    }

    let mut errors = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if !is_daytime_prefix(&tokens[i]) || tokens[i + 1].token_type != TokenType::Hash {
            i += 1;
            continue;
        }
        let start = i + 2;
        let mut end = start;
        while tokens.get(end).is_some_and(is_literal_token) {
            end += 1;
        }
        let literal = &tokens[start..end];
        if time_colons(literal) == 1 && !seconds_follow_after_gap(literal, &tokens[end..]) {
            let span = match literal.last() {
                Some(last) => dsl::core::SourceSpan::join(&tokens[i].span, &last.span),
                None => tokens[i].span.clone(),
            };
            errors.push(Diagnostic::problem(
                Problem::TimeOfDayWithoutSecondsNotAllowed,
                Label::span(span, "time without seconds"),
            ));
        }
        i = end.max(i + 2);
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod test {
    use dsl::core::FileId;
    use ironplc_problems::Problem;
    use rstest::rstest;

    use crate::lexer::tokenize;
    use crate::options::CompilerOptions;

    use super::apply;

    fn codes(source: &str, allow: bool) -> Vec<String> {
        let (tokens, _) = tokenize(source, &FileId::default(), 0, 0);
        let options = CompilerOptions {
            allow_time_of_day_without_seconds: allow,
            ..CompilerOptions::default()
        };
        match apply(&tokens, &options) {
            Ok(()) => vec![],
            Err(diagnostics) => diagnostics.into_iter().map(|d| d.code).collect(),
        }
    }

    #[rstest]
    #[case::tod("t := TOD#12:30;")]
    #[case::time_of_day("t := TIME_OF_DAY#12:30;")]
    #[case::dt("t := DT#2000-01-01-00:00;")]
    #[case::date_and_time("t := DATE_AND_TIME#2000-01-01-00:00;")]
    #[case::case_label("CASE t OF TOD#12:30: x := 1; END_CASE")]
    fn apply_when_seconds_left_out_and_flag_off_then_error(#[case] source: &str) {
        assert_eq!(
            vec![Problem::TimeOfDayWithoutSecondsNotAllowed
                .code()
                .to_string()],
            codes(source, false)
        );
    }

    #[test]
    fn apply_when_seconds_left_out_and_flag_on_then_ok() {
        assert!(codes("t := TOD#12:30; d := DT#2000-01-01-00:00;", true).is_empty());
    }

    #[rstest]
    #[case::tod("t := TOD#12:30:00;")]
    #[case::fraction("t := TOD#12:30:00.250;")]
    #[case::dt("t := DT#2000-01-01-00:00:00;")]
    #[case::case_label("CASE t OF TOD#12:30:00: x := 1; END_CASE")]
    #[case::case_label_no_space("CASE t OF TOD#12:30:00:x := 1; END_CASE")]
    #[case::seconds_after_gap("t := TOD#12:30 :00;")]
    #[case::seconds_after_gap_after_colon("t := TOD#12:30: 00;")]
    fn apply_when_seconds_written_then_ok(#[case] source: &str) {
        assert!(codes(source, false).is_empty());
    }
}
