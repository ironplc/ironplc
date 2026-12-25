//! Validation rule: reject the microsecond (`us`) and nanosecond (`ns`) units
//! of a duration literal unless the `allow_sub_millisecond_units` flag is set.
//! IEC 61131-3:2013 adds them; Edition 2 has `d`, `h`, `m`, `s` and `ms` only
//! (REQ-TL-010 in `specs/design/time-literals.md`).
//!
//! A unit is an identifier only inside a duration literal, so the rule reads
//! the units [`duration_intervals`] finds, and an ordinary identifier `us` is
//! never reported.

use dsl::diagnostic::{Diagnostic, Label};
use ironplc_problems::Problem;

use crate::{
    options::CompilerOptions,
    token::{Token, TokenType},
    xform_split_duration_units::duration_intervals,
};

fn is_sub_millisecond_unit(tok: &Token) -> bool {
    tok.token_type == TokenType::Identifier
        && (tok.text.eq_ignore_ascii_case("us") || tok.text.eq_ignore_ascii_case("ns"))
}

pub fn apply(tokens: &[Token], options: &CompilerOptions) -> Result<(), Vec<Diagnostic>> {
    if options.allow_sub_millisecond_units {
        return Ok(());
    }

    let errors: Vec<Diagnostic> = duration_intervals(tokens)
        .into_iter()
        .flatten()
        .filter(|t| is_sub_millisecond_unit(t))
        .map(|t| {
            Diagnostic::problem(
                Problem::SubMillisecondUnitNotAllowed,
                Label::span(t.span.clone(), "duration unit"),
            )
        })
        .collect();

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

    use crate::lexer::tokenize;
    use crate::options::CompilerOptions;
    use crate::xform_split_duration_units;

    use super::apply;

    fn codes(source: &str, allow: bool) -> Vec<String> {
        let (tokens, _) = tokenize(source, &FileId::default(), 0, 0);
        let tokens = xform_split_duration_units::apply(tokens);
        let options = CompilerOptions {
            allow_sub_millisecond_units: allow,
            ..CompilerOptions::default()
        };
        match apply(&tokens, &options) {
            Ok(()) => vec![],
            Err(diagnostics) => diagnostics.into_iter().map(|d| d.code).collect(),
        }
    }

    #[test]
    fn apply_when_us_and_ns_and_flag_off_then_error_for_each() {
        let code = Problem::SubMillisecondUnitNotAllowed.code().to_string();
        assert_eq!(vec![code.clone(), code], codes("T#1ms2US3ns", false));
    }

    #[test]
    fn apply_when_us_and_flag_on_then_ok() {
        assert!(codes("T#1ms2us3ns", true).is_empty());
    }

    #[test]
    fn apply_when_millisecond_units_and_flag_off_then_ok() {
        assert!(codes("T#1d2h3m4s5.5ms", false).is_empty());
    }

    #[test]
    fn apply_when_identifier_us_outside_duration_then_ok() {
        assert!(codes("us := ns + T#5s;", false).is_empty());
    }
}
