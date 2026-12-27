//! Validation rule: reject `THIS` as a pointer, dereferenced (`THIS^`) or
//! used as a value, unless `--allow-this-pointer` is set (P4143).
//!
//! The flag is apart from `--allow-fb-inheritance` because a target may have
//! methods and inheritance but no pointer to the instance: such a target
//! writes `THIS.x`. That spelling is not a pointer, so this rule leaves it to
//! the parser. `SUPER^` is not affected.
//!
//! Without `--allow-fb-inheritance` the `THIS` keyword demotes to an
//! identifier before this rule runs, so the rule sees no `THIS` token.
//!
//! This checks tokens rather than the parsed library because the analyzer
//! writes a call of a block's own method by its bare name as a call on
//! `THIS^` (`xform_resolve_self_method_calls`), and that call is not one the
//! source spells.

use dsl::diagnostic::{Diagnostic, Label};
use ironplc_problems::Problem;

use crate::{
    options::CompilerOptions,
    token::{Token, TokenType},
};

fn is_trivia(t: &TokenType) -> bool {
    matches!(
        t,
        TokenType::Whitespace | TokenType::Newline | TokenType::Comment | TokenType::Pragma
    )
}

pub fn apply(tokens: &[Token], options: &CompilerOptions) -> Result<(), Vec<Diagnostic>> {
    if options.allow_this_pointer {
        return Ok(());
    }

    let mut errors = vec![];
    let mut significant = tokens
        .iter()
        .filter(|t| !is_trivia(&t.token_type))
        .peekable();
    while let Some(tok) = significant.next() {
        let is_member = significant
            .peek()
            .is_some_and(|next| next.token_type == TokenType::Period);
        if tok.token_type == TokenType::This && !is_member {
            errors.push(Diagnostic::problem(
                Problem::ThisPointerNotAllowed,
                Label::span(tok.span.clone(), "THIS as a pointer"),
            ));
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod test {
    use crate::test_rule_helpers::token;
    use ironplc_problems::Problem;

    use crate::{
        options::CompilerOptions,
        token::{Token, TokenType},
    };

    /// `THIS (* c *) ^`
    fn dereferenced() -> Vec<Token> {
        vec![
            token(TokenType::This, "THIS"),
            token(TokenType::Whitespace, " "),
            token(TokenType::Comment, "(* c *)"),
            token(TokenType::Caret, "^"),
        ]
    }

    token_rule_err!(
        apply_when_this_dereferenced_and_flag_off_then_error,
        dereferenced(),
        [Problem::ThisPointerNotAllowed]
    );

    token_rule_err!(
        apply_when_this_as_value_and_flag_off_then_error,
        vec![
            token(TokenType::This, "THIS"),
            token(TokenType::Semicolon, ";"),
        ],
        [Problem::ThisPointerNotAllowed]
    );

    token_rule_ok!(
        apply_when_this_dereferenced_and_flag_on_then_ok,
        dereferenced(),
        CompilerOptions {
            allow_this_pointer: true,
            ..CompilerOptions::default()
        }
    );

    token_rule_ok!(
        apply_when_this_member_and_flag_off_then_ok,
        vec![
            token(TokenType::This, "THIS"),
            token(TokenType::Period, "."),
            token(TokenType::Identifier, "x"),
        ]
    );

    token_rule_ok!(
        apply_when_super_dereferenced_and_flag_off_then_ok,
        vec![
            token(TokenType::Super, "SUPER"),
            token(TokenType::Caret, "^"),
        ]
    );
}
