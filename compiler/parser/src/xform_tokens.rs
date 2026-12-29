use dsl::core::FileId;

use crate::options::CompilerOptions;
use crate::token::{Token, TokenType};

fn semicolon_like(tok: &Token) -> Token {
    Token {
        token_type: TokenType::Semicolon,
        span: tok.span.clone(),
        line: tok.line,
        col: tok.col,
        text: "".to_owned(),
    }
}

/// A statement construct that is open at the current token: the statement's
/// opening keyword has been seen but not its closing keyword.
#[derive(Clone, Copy, Debug, PartialEq)]
enum OpenConstruct {
    Case,
    If,
}

/// Whether any `CASE` is open, however deeply nested.
fn in_case(open_constructs: &[OpenConstruct]) -> bool {
    open_constructs.contains(&OpenConstruct::Case)
}

/// Closes the innermost open construct of `kind` and every construct opened
/// inside it. Does nothing when no construct of `kind` is open.
fn pop_through(open_constructs: &mut Vec<OpenConstruct>, kind: OpenConstruct) {
    if let Some(pos) = open_constructs.iter().rposition(|c| *c == kind) {
        open_constructs.truncate(pos);
    }
}

/// Whether the token carries no syntax: whitespace, a new line, a comment or
/// a pragma.
fn is_trivia(tok: &Token) -> bool {
    matches!(
        tok.token_type,
        TokenType::Whitespace | TokenType::Newline | TokenType::Comment | TokenType::Pragma
    )
}

/// Finds the colons inside time-of-day and date-and-time literals
/// (`TOD#12:00:00`, `LDT#2024-01-02-12:00:00.5`), which are not the colon
/// that ends a `CASE` label.
///
/// A daytime has exactly two colons, and the grammar allows no whitespace
/// inside the literal, so any token that cannot be part of one ends it. An
/// incomplete literal therefore never hides the colon of a later label.
#[derive(Clone, Copy, Debug, PartialEq)]
enum DaytimeLiteral {
    /// Not in a literal.
    Outside,
    /// After the type name that starts a literal when a `#` follows.
    Prefix,
    /// After the `#`, in the date or the hour.
    BeforeMinute,
    /// After the first colon, in the minute.
    BeforeSecond,
}

impl DaytimeLiteral {
    /// Moves past `token_type`. Returns whether it is a colon of a literal.
    fn advance(&mut self, token_type: &TokenType) -> bool {
        let (next, is_literal_colon) = match (*self, token_type) {
            (
                _,
                TokenType::TimeOfDay | TokenType::DateAndTime | TokenType::Ltod | TokenType::Ldt,
            ) => (Self::Prefix, false),
            (Self::Prefix, TokenType::Hash) => (Self::BeforeMinute, false),
            (Self::BeforeMinute, TokenType::Colon) => (Self::BeforeSecond, true),
            (Self::BeforeSecond, TokenType::Colon) => (Self::Outside, true),
            (Self::BeforeMinute, TokenType::Digits | TokenType::Minus)
            | (Self::BeforeSecond, TokenType::Digits) => (*self, false),
            _ => (Self::Outside, false),
        };
        *self = next;
        is_literal_colon
    }
}

/// Adds a semicolon after keyword statements to terminate the statement, and
/// fills in a missing statement for a completely empty `CASE` branch.
///
/// IEC 61131-3 requires a semicolon after each statement but many programs
/// do not have a semicolon after named keywords. This function inserts the
/// semicolon token after keyword statements (when the semicolon does not
/// exist) so that the token stream is valid.
///
/// It also handles a `CASE` branch with no statements at all (a label that
/// falls straight through to the next label, `ELSE`, or `END_CASE` --
/// confirmed against real TwinCAT output). Strict IEC 61131-3 only allows
/// this via an explicit empty statement (`5: ;`); this inserts that `;`
/// when a branch is otherwise completely empty, turning `5:` into the
/// already-legal `5: ;` before the grammar ever sees it. A `CASE`'s `ELSE`
/// body is a statement list like a branch's, so an `ELSE` followed straight
/// by `END_CASE` likewise becomes `ELSE ; END_CASE` (TwinCAT accepts it;
/// TcUnit relies on it). An `IF`'s `ELSE` is left alone.
///
/// Both fixups are only applied when `options.allow_missing_semicolon` is set.
pub fn insert_keyword_statement_terminators(
    input: Vec<Token>,
    _file_id: &FileId,
    options: &CompilerOptions,
) -> Vec<Token> {
    if !options.allow_missing_semicolon {
        return input;
    }

    let mut output = Vec::new();

    let mut in_end_statement = false;

    // Tracks the open CASE and IF constructs and, within a CASE, whether
    // we're still waiting for the first statement of the current branch
    // (right after a case label's `:`). While waiting, tokens that could
    // still be part of either an empty branch's case list (the next label)
    // or a real statement -- digits, identifiers, `,`, `..`, `#`, sign --
    // are buffered rather than emitted immediately, since we can't tell
    // them apart until we see whichever comes first: an unambiguous
    // statement token (`:=`, `(`, `[`, `^`, or a statement keyword) or
    // the next branch terminator (another `:`, `ELSE`, `END_CASE`).
    // Reaching a terminator while still waiting means the branch was empty.
    // `.` is buffered too: it may be part of a statement (`s.a := 1;`) or of
    // the next label, a dotted enumerated value (`Color.Red:`,
    // `Lib.Type.value:`). A statement still reveals itself by a later token
    // before any `:`.
    let mut open_constructs: Vec<OpenConstruct> = Vec::new();
    let mut awaiting_case_branch_statement = false;
    let mut case_branch_buffer: Vec<Token> = Vec::new();
    // Whether the last significant token was a CASE's `ELSE`, so its body
    // has no statement yet.
    let mut awaiting_case_else_statement = false;
    let mut daytime_literal = DaytimeLiteral::Outside;

    for tok in input {
        let is_literal_colon = daytime_literal.advance(&tok.token_type);

        if awaiting_case_else_statement && !is_trivia(&tok) {
            // `ELSE` followed straight by `END_CASE`: the ELSE body is empty,
            // so give it the explicit empty statement strict IEC allows.
            if tok.token_type == TokenType::EndCase {
                output.push(semicolon_like(&tok));
            }
            awaiting_case_else_statement = false;
        }

        match tok.token_type {
            TokenType::Case => {
                if awaiting_case_branch_statement {
                    output.append(&mut case_branch_buffer);
                    awaiting_case_branch_statement = false;
                }
                open_constructs.push(OpenConstruct::Case);
                output.push(tok);
                continue;
            }
            TokenType::Colon if in_case(&open_constructs) && !is_literal_colon => {
                if awaiting_case_branch_statement {
                    output.push(semicolon_like(&tok));
                    output.append(&mut case_branch_buffer);
                }
                awaiting_case_branch_statement = true;
                output.push(tok);
                continue;
            }
            TokenType::EndCase if in_case(&open_constructs) => {
                if awaiting_case_branch_statement {
                    output.push(semicolon_like(&tok));
                    output.append(&mut case_branch_buffer);
                    awaiting_case_branch_statement = false;
                }
                pop_through(&mut open_constructs, OpenConstruct::Case);
            }
            TokenType::Else if open_constructs.last() == Some(&OpenConstruct::Case) => {
                if awaiting_case_branch_statement {
                    output.push(semicolon_like(&tok));
                    output.append(&mut case_branch_buffer);
                    awaiting_case_branch_statement = false;
                }
                // The ELSE body may also be empty. Wait for its first token
                // other than whitespace, a comment or a pragma.
                awaiting_case_else_statement = true;
            }
            TokenType::Semicolon if awaiting_case_branch_statement => {
                // The branch already has an explicit empty statement
                // (`5: ;`) -- nothing to insert, just stop waiting.
                output.append(&mut case_branch_buffer);
                awaiting_case_branch_statement = false;
            }
            TokenType::Assignment
            | TokenType::LeftParen
            | TokenType::LeftBracket
            | TokenType::Caret
            | TokenType::If
            | TokenType::For
            | TokenType::While
            | TokenType::Repeat
            | TokenType::Return
            | TokenType::Exit
            | TokenType::Continue
                if awaiting_case_branch_statement =>
            {
                // Unambiguous start of a real statement.
                output.append(&mut case_branch_buffer);
                awaiting_case_branch_statement = false;
            }
            _ if awaiting_case_branch_statement => {
                case_branch_buffer.push(tok);
                continue;
            }
            _ => {}
        }

        // Track IF...END_IF so that later code can tell which construct an
        // `ELSE` belongs to. A statement keyword above has already ended any
        // wait for a CASE branch's first statement.
        match tok.token_type {
            TokenType::If => open_constructs.push(OpenConstruct::If),
            TokenType::EndIf => pop_through(&mut open_constructs, OpenConstruct::If),
            _ => {}
        }

        // Insert a semicolon after a keyword statement terminator
        // (END_IF, END_CASE, ...) when the source omitted it.
        // `END_UNION` is a terminator only when it is a keyword: this runs
        // before keyword demotion, so without `--allow-union` the token is
        // still `EndUnion` here although it will become an identifier.
        let ends_keyword_statement = match tok.token_type {
            TokenType::EndIf
            | TokenType::EndStruct
            | TokenType::EndWhile
            | TokenType::EndFor
            | TokenType::EndCase
            | TokenType::EndRepeat => true,
            TokenType::EndUnion => options.allow_union,
            _ => false,
        };
        if !in_end_statement && ends_keyword_statement {
            in_end_statement = true;
        } else if in_end_statement && tok.token_type == TokenType::Semicolon {
            // The source already has the semicolon — no insertion needed.
            in_end_statement = false;
        } else if in_end_statement
            && tok.token_type != TokenType::Comment
            && tok.token_type != TokenType::Whitespace
        {
            // TODO remove the span and line/col
            output.push(Token {
                token_type: TokenType::Semicolon,
                span: tok.span.clone(),
                line: tok.line,
                col: tok.col,
                text: "".to_owned(),
            });
            in_end_statement = false;
        }

        output.push(tok);
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pop_through_when_kind_open_then_closes_it_and_inner_constructs() {
        let mut open = vec![OpenConstruct::Case, OpenConstruct::If, OpenConstruct::Case];
        pop_through(&mut open, OpenConstruct::If);
        assert_eq!(open, vec![OpenConstruct::Case]);
    }

    #[test]
    fn pop_through_when_kind_not_open_then_unchanged() {
        let mut open = vec![OpenConstruct::If];
        pop_through(&mut open, OpenConstruct::Case);
        assert_eq!(open, vec![OpenConstruct::If]);
    }

    #[test]
    fn in_case_when_case_under_if_then_true() {
        assert!(in_case(&[OpenConstruct::Case, OpenConstruct::If]));
        assert!(!in_case(&[OpenConstruct::If]));
    }

    fn literal_colons(tokens: &[TokenType]) -> Vec<bool> {
        let mut literal = DaytimeLiteral::Outside;
        tokens.iter().map(|t| literal.advance(t)).collect()
    }

    #[test]
    fn advance_when_third_colon_after_prefix_then_not_literal_colon() {
        use TokenType::*;
        assert_eq!(
            literal_colons(&[TimeOfDay, Hash, Digits, Colon, Digits, Colon, Digits, Colon]),
            vec![false, false, false, true, false, true, false, false]
        );
    }

    #[test]
    fn advance_when_literal_incomplete_then_later_colon_not_literal_colon() {
        use TokenType::*;
        assert_eq!(
            literal_colons(&[TimeOfDay, Hash, Digits, Colon, Digits, Semicolon, Digits, Colon]),
            vec![false, false, false, true, false, false, false, false]
        );
    }

    #[test]
    fn advance_when_other_type_prefix_then_not_literal_colon() {
        use TokenType::*;
        assert_eq!(literal_colons(&[Int, Hash, Digits, Colon]), vec![false; 4]);
    }
}
