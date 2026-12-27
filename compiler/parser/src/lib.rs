// Allow large errors because this is a compiler - we expect large errors.
#![allow(clippy::result_large_err)]
extern crate ironplc_dsl as dsl;

// Declared before the rule modules so the token-rule test macros are in scope
// for their inline `#[cfg(test)] mod test`.
#[cfg(test)]
#[macro_use]
mod test_rule_macros;

pub mod attribute;
pub mod declarations;
mod lexer;
pub mod options;
mod parser;
mod preprocessor;
mod rule_no_empty_var_blocks;
mod rule_token_no_c_style_comment;
mod rule_token_no_conditional_return;
mod rule_token_no_omitted_call_argument;
mod rule_token_no_paren_string_length;
mod rule_token_no_partial_access_syntax;
mod rule_token_no_pou_header_semicolon;
mod rule_token_no_sub_millisecond_unit;
mod rule_token_no_time_of_day_without_seconds;
mod rule_token_no_trailing_call_comma;
mod rule_token_radix_subrange_bound;
mod rule_token_string_escape;
mod vars;
mod xform_assign_file_id;
mod xform_collapse_pragmas;
mod xform_demote_keywords;
mod xform_split_duration_units;
mod xform_tokens;

use crate::parser::{parse_library, parse_statements};
use dsl::{core::FileId, diagnostic::Diagnostic};
use ironplc_dsl::common::Library;
use ironplc_dsl::textual::StmtKind;
use lexer::tokenize;
use options::CompilerOptions;
use preprocessor::preprocess;
use token::Token;
use xform_tokens::insert_keyword_statement_terminators;

#[cfg(test)]
mod test_rule_conventions;
#[cfg(test)]
mod test_rule_helpers;
#[cfg(test)]
mod tests;

// Spec conformance testing infrastructure (test-only).
#[cfg(test)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}
#[cfg(test)]
mod spec_conformance;
#[cfg(test)]
mod spec_conformance_adr;
#[cfg(test)]
mod spec_conformance_behavior_policies;
#[cfg(test)]
mod spec_conformance_global_references;
#[cfg(test)]
mod spec_conformance_pointer_to;
#[cfg(test)]
mod spec_conformance_string_literals;
pub mod token;

/// Tokenize a IEC 61131 program.
///
/// Returns a list of tokens and a list of diagnostics. This does not return a result
/// because we usually continue with parsing even if there are token errors because
/// that will give the context of what was wrong in the location with the error.
///
/// The offset parameters allow tokenizing embedded content (like ST body from XML)
/// where the content doesn't start at the beginning of the file:
/// - `line_offset`: The line number (0-based) where this content starts
/// - `col_offset`: The column number (0-based) where this content starts
pub fn tokenize_program(
    source: &str,
    file_id: &FileId,
    options: &CompilerOptions,
    line_offset: usize,
    col_offset: usize,
) -> (Vec<Token>, Vec<Diagnostic>) {
    let source = preprocess(source);
    let (tokens, mut errors) = tokenize(&source, file_id, line_offset, col_offset);

    let tokens = xform_collapse_pragmas::apply(tokens, options);
    let tokens = xform_split_duration_units::apply(tokens);
    let mut tokens = insert_keyword_statement_terminators(tokens, file_id, options);
    xform_demote_keywords::apply(&mut tokens, options);
    let result = check_tokens(&tokens, options);
    match result {
        Ok(_) => {}
        Err(mut diagnostics) => errors.append(&mut diagnostics),
    }

    (tokens, errors)
}

#[allow(clippy::type_complexity)]
fn check_tokens(tokens: &[Token], options: &CompilerOptions) -> Result<(), Vec<Diagnostic>> {
    let rules: Vec<fn(&[Token], &CompilerOptions) -> Result<(), Vec<Diagnostic>>> = vec![
        rule_token_no_c_style_comment::apply,
        rule_token_no_conditional_return::apply,
        rule_token_no_omitted_call_argument::apply,
        rule_no_empty_var_blocks::apply,
        rule_token_no_partial_access_syntax::apply,
        rule_token_no_paren_string_length::apply,
        rule_token_no_pou_header_semicolon::apply,
        rule_token_no_time_of_day_without_seconds::apply,
        rule_token_no_sub_millisecond_unit::apply,
        rule_token_no_trailing_call_comma::apply,
        rule_token_radix_subrange_bound::apply,
        rule_token_string_escape::apply,
    ];

    let mut errors = vec![];
    for rule in rules {
        match rule(tokens, options) {
            Ok(_) => {}
            Err(mut diagnostics) => errors.append(&mut diagnostics),
        };
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(())
}

/// Parse a full IEC 61131 program.
pub fn parse_program(
    source: &str,
    file_id: &FileId,
    options: &CompilerOptions,
) -> Result<Library, Diagnostic> {
    let mut result = tokenize_program(source, file_id, options, 0, 0);
    if !result.1.is_empty() {
        return Err(result.1.remove(0));
    }

    let pack_modes = attribute::PackModes::of(&result.0);
    let library = parse_library(result.0).map(|elements| Library { elements })?;
    let library = pack_modes.record(library);

    // The parser does not know how to assign the file identifier, so transform the input as
    // a post-processing step.
    xform_assign_file_id::apply(library, file_id)
}

/// Parse ST (Structured Text) body content into statements.
///
/// This is useful for parsing ST body content from PLCopen XML files
/// where only the statements (not the full POU declaration) are provided.
///
/// The offset parameters allow parsing embedded content where the content
/// doesn't start at the beginning of the file:
/// - `line_offset`: The line number (0-based) where this content starts
/// - `col_offset`: The column number (0-based) where this content starts
///
/// Leading and trailing whitespace is automatically trimmed, with the offset
/// adjusted accordingly to maintain accurate source positions.
pub fn parse_st_statements(
    source: &str,
    file_id: &FileId,
    options: &CompilerOptions,
    line_offset: usize,
    col_offset: usize,
) -> Result<Vec<StmtKind>, Diagnostic> {
    if source.trim().is_empty() {
        return Ok(vec![]);
    }

    // Calculate adjusted offset after skipping leading whitespace
    let (trimmed_source, adjusted_line, adjusted_col) =
        skip_leading_whitespace(source, line_offset, col_offset);

    let mut result = tokenize_program(
        trimmed_source,
        file_id,
        options,
        adjusted_line,
        adjusted_col,
    );
    if !result.1.is_empty() {
        return Err(result.1.remove(0));
    }

    parse_statements(result.0)
}

/// Skip leading whitespace and calculate the adjusted line/column offset.
///
/// Returns (trimmed_source, adjusted_line_offset, adjusted_col_offset).
fn skip_leading_whitespace(
    source: &str,
    line_offset: usize,
    col_offset: usize,
) -> (&str, usize, usize) {
    let mut line = line_offset;
    let mut col = col_offset;
    let mut start_idx = 0;

    for (idx, ch) in source.char_indices() {
        match ch {
            '\n' => {
                line += 1;
                col = 0;
                start_idx = idx + 1;
            }
            ' ' | '\t' | '\r' => {
                col += 1;
                start_idx = idx + 1;
            }
            _ => break,
        }
    }

    (source[start_idx..].trim_end(), line, col)
}
