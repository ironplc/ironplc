//! The attribute pragmas (`{attribute 'name'}`) that IronPLC interprets.
//!
//! A pragma is one opaque token that the grammar skips like a comment (see
//! `xform_collapse_pragmas`), so no declaration in the parsed library holds
//! one. What an attribute says about a declaration is read here, from the
//! declaration's tokens.

use dsl::core::FileId;

use crate::options::CompilerOptions;
use crate::token::{Token, TokenType};
use crate::tokenize_program;

/// The attribute that makes the name of a TwinCAT global variable list, or of
/// an enumeration, required to reach what it declares.
const QUALIFIED_ONLY: &str = "qualified_only";

/// Whether the global variable list (`.TcGVL`) declared by `declaration` has
/// `{attribute 'qualified_only'}`.
///
/// TwinCAT gives the attribute to a list as a whole, and it goes above the
/// first `VAR_GLOBAL`. So only the pragmas that come before the first block
/// count: one above a later block says nothing about the list, nor about
/// that block.
pub fn is_qualified_only_list(declaration: &str, options: &CompilerOptions) -> bool {
    let (tokens, _) = tokenize_program(declaration, &FileId::default(), options, 0, 0);
    tokens
        .iter()
        .take_while(|token| is_before_declaration(token))
        .filter(|token| token.token_type == TokenType::Pragma)
        .any(|pragma| attribute_name(&pragma.text) == Some(QUALIFIED_ONLY))
}

/// Whether `token` can come before the first declaration: whitespace, a new
/// line, a comment or a pragma.
fn is_before_declaration(token: &Token) -> bool {
    matches!(
        token.token_type,
        TokenType::Whitespace | TokenType::Newline | TokenType::Comment | TokenType::Pragma
    )
}

/// The name of the attribute that `pragma`, the text of a pragma with its
/// braces, gives, or `None` for a pragma that is not an attribute.
///
/// An attribute may have a value (`{attribute 'pack_mode' := '1'}`), which is
/// not part of its name.
fn attribute_name(pragma: &str) -> Option<&str> {
    let content = pragma.strip_prefix('{')?.trim_start();
    let keyword = content.get(..ATTRIBUTE.len())?;
    if !keyword.eq_ignore_ascii_case(ATTRIBUTE) {
        return None;
    }
    let quoted = content[ATTRIBUTE.len()..].trim_start().strip_prefix('\'')?;
    quoted.split_once('\'').map(|(name, _)| name)
}

/// The word that begins an attribute pragma.
const ATTRIBUTE: &str = "attribute";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::Dialect;

    fn is_qualified_only(declaration: &str) -> bool {
        is_qualified_only_list(
            declaration,
            &CompilerOptions::from_dialect(Dialect::TwinCat),
        )
    }

    #[test]
    fn is_qualified_only_list_when_attribute_above_first_block_then_true() {
        assert!(is_qualified_only(
            "{attribute 'qualified_only'}\nVAR_GLOBAL\n x : INT;\nEND_VAR"
        ));
    }

    #[test]
    fn is_qualified_only_list_when_no_attribute_then_false() {
        assert!(!is_qualified_only("VAR_GLOBAL\n x : INT;\nEND_VAR"));
    }

    #[test]
    fn is_qualified_only_list_when_among_comments_and_other_pragmas_then_true() {
        assert!(is_qualified_only(
            "// The axes\n{attribute 'linkalways'}\n(* reviewed *)\n\
             { attribute 'qualified_only' }\n{warning disable C0001}\n\
             VAR_GLOBAL\n x : INT;\nEND_VAR"
        ));
    }

    #[test]
    fn is_qualified_only_list_when_attribute_in_comment_then_false() {
        assert!(!is_qualified_only(
            "// {attribute 'qualified_only'}\n(* {attribute 'qualified_only'} *)\n\
             VAR_GLOBAL\n x : INT;\nEND_VAR"
        ));
    }

    #[test]
    fn is_qualified_only_list_when_attribute_above_later_block_then_false() {
        assert!(!is_qualified_only(
            "VAR_GLOBAL CONSTANT\n x : INT := 1;\nEND_VAR\n\
             {attribute 'qualified_only'}\nVAR_GLOBAL\n y : INT;\nEND_VAR"
        ));
    }

    #[test]
    fn is_qualified_only_list_when_attribute_on_variable_then_false() {
        assert!(!is_qualified_only(
            "VAR_GLOBAL\n {attribute 'qualified_only'}\n x : INT;\nEND_VAR"
        ));
    }

    #[test]
    fn is_qualified_only_list_when_pragmas_not_allowed_then_false() {
        assert!(!is_qualified_only_list(
            "{attribute 'qualified_only'}\nVAR_GLOBAL\n x : INT;\nEND_VAR",
            &CompilerOptions::default(),
        ));
    }

    #[test]
    fn attribute_name_when_attribute_has_value_then_name_only() {
        assert_eq!(
            attribute_name("{attribute 'pack_mode' := '1'}"),
            Some("pack_mode")
        );
    }

    #[test]
    fn attribute_name_when_not_an_attribute_then_none() {
        for pragma in [
            "{warning 'qualified_only'}",
            "{attribute}",
            "{attribute qualified_only}",
            "{attribute 'qualified_only}",
            "{é 'qualified_only'}",
            "{}",
        ] {
            assert_eq!(attribute_name(pragma), None, "{pragma}");
        }
    }
}
