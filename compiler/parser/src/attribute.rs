//! The attribute pragmas (`{attribute 'name'}`) that IronPLC interprets.
//!
//! A pragma is one opaque token that the grammar skips like a comment (see
//! `xform_collapse_pragmas`), so no declaration in the parsed library holds
//! one. What an attribute says about a declaration is read here, from the
//! declaration's tokens.

use std::collections::HashMap;
use std::convert::Infallible;

use dsl::common::{Library, StructureDeclaration};
use dsl::core::{FileId, Located};
use dsl::fold::Fold;

use crate::options::CompilerOptions;
use crate::token::{Token, TokenType};
use crate::tokenize_program;

/// The attribute that makes the name of a TwinCAT global variable list, or of
/// an enumeration, required to reach what it declares.
const QUALIFIED_ONLY: &str = "qualified_only";

/// The attribute that says how closely the elements of a structure are
/// packed.
const PACK_MODE: &str = "pack_mode";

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
        .any(|pragma| {
            attribute(&pragma.text).is_some_and(|attribute| attribute.name == QUALIFIED_ONLY)
        })
}

/// The `{attribute 'pack_mode'}` of each structure of a program.
///
/// The attribute goes above the declaration: before `TYPE`, or before the
/// structure's name where the `TYPE` declares several. One between the name
/// and `STRUCT` counts too, so that it is not ignored without a word.
pub(crate) struct PackModes {
    /// The value of the attribute, by where the structure's name starts.
    by_name: HashMap<usize, String>,
}

impl PackModes {
    pub(crate) fn of(tokens: &[Token]) -> Self {
        let mut by_name = HashMap::new();
        // The attribute and the name that a `STRUCT` would belong to here.
        let mut pack_mode = None;
        let mut name = None;
        for token in tokens {
            match token.token_type {
                TokenType::Pragma => {
                    if let Some(value) = pack_mode_of(&token.text) {
                        pack_mode = Some(value);
                    }
                }
                TokenType::Whitespace
                | TokenType::Newline
                | TokenType::Comment
                | TokenType::Type
                | TokenType::Colon => {}
                TokenType::Identifier => name = Some(token.span.start),
                TokenType::Struct | TokenType::Union => {
                    by_name.extend(name.take().zip(pack_mode.take()));
                }
                // Something else is declared here, or the declaration ends.
                _ => pack_mode = None,
            }
        }
        PackModes { by_name }
    }

    /// `library`, parsed from the tokens, with the attribute on each
    /// structure that has it.
    pub(crate) fn record(mut self, library: Library) -> Library {
        if self.by_name.is_empty() {
            return library;
        }
        let Ok(library) = self.fold_library(library);
        library
    }
}

impl Fold<Infallible> for PackModes {
    fn fold_structure_declaration(
        &mut self,
        node: StructureDeclaration,
    ) -> Result<StructureDeclaration, Infallible> {
        let pack_mode = self.by_name.remove(&node.type_name.span().start);
        Ok(StructureDeclaration { pack_mode, ..node })
    }
}

/// The value that `pragma` gives `pack_mode`, empty if it gives none, or
/// `None` for another pragma.
fn pack_mode_of(pragma: &str) -> Option<String> {
    attribute(pragma)
        .filter(|attribute| attribute.name.eq_ignore_ascii_case(PACK_MODE))
        .map(|attribute| attribute.value.unwrap_or_default().to_string())
}

/// Whether `token` can come before the first declaration: whitespace, a new
/// line, a comment or a pragma.
fn is_before_declaration(token: &Token) -> bool {
    matches!(
        token.token_type,
        TokenType::Whitespace | TokenType::Newline | TokenType::Comment | TokenType::Pragma
    )
}

/// An attribute pragma: `{attribute 'pack_mode' := '1'}`.
#[derive(Debug, PartialEq)]
struct Attribute<'a> {
    name: &'a str,
    /// What follows `:=`, for an attribute that has a value.
    value: Option<&'a str>,
}

/// The attribute that `pragma`, the text of a pragma with its braces, gives,
/// or `None` for a pragma that is not an attribute.
fn attribute(pragma: &str) -> Option<Attribute<'_>> {
    let content = pragma.strip_prefix('{')?.trim_start();
    let keyword = content.get(..ATTRIBUTE.len())?;
    if !keyword.eq_ignore_ascii_case(ATTRIBUTE) {
        return None;
    }
    let (name, rest) = quoted(&content[ATTRIBUTE.len()..])?;
    let value = rest.trim_start().strip_prefix(":=").and_then(quoted);
    Some(Attribute {
        name,
        value: value.map(|(value, _)| value),
    })
}

/// The text in the quotes that `text` starts with, and what follows them.
fn quoted(text: &str) -> Option<(&str, &str)> {
    text.trim_start().strip_prefix('\'')?.split_once('\'')
}

/// The word that begins an attribute pragma.
const ATTRIBUTE: &str = "attribute";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::Dialect;
    use crate::parse_program;
    use dsl::visitor::Visitor;
    use rstest::rstest;
    use spec_test_macro::spec_test;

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

    #[rstest]
    #[case::without_value("{attribute 'qualified_only'}", "qualified_only", None)]
    #[case::with_value("{attribute 'pack_mode' := '1'}", "pack_mode", Some("1"))]
    #[case::without_spaces("{attribute'pack_mode':='1'}", "pack_mode", Some("1"))]
    #[case::empty_value("{attribute 'pack_mode' := ''}", "pack_mode", Some(""))]
    #[case::value_without_quotes("{attribute 'pack_mode' := 1}", "pack_mode", None)]
    fn attribute_when_attribute_then_name_and_value(
        #[case] pragma: &str,
        #[case] name: &str,
        #[case] value: Option<&str>,
    ) {
        assert_eq!(attribute(pragma), Some(Attribute { name, value }));
    }

    #[test]
    fn attribute_when_not_an_attribute_then_none() {
        for pragma in [
            "{warning 'qualified_only'}",
            "{attribute}",
            "{attribute qualified_only}",
            "{attribute 'qualified_only}",
            "{é 'qualified_only'}",
            "{}",
        ] {
            assert_eq!(attribute(pragma), None, "{pragma}");
        }
    }

    /// The structures that `source` declares, each with its `pack_mode`.
    struct Structures(Vec<(String, Option<String>)>);

    impl Visitor<Infallible> for Structures {
        type Value = ();

        fn visit_structure_declaration(
            &mut self,
            node: &StructureDeclaration,
        ) -> Result<(), Infallible> {
            self.0
                .push((node.type_name.to_string(), node.pack_mode.clone()));
            Ok(())
        }
    }

    fn pack_modes(source: &str) -> Vec<(String, Option<String>)> {
        let options = CompilerOptions::from_dialect(Dialect::TwinCat);
        let library = parse_program(source, &FileId::default(), &options).unwrap();
        let mut structures = Structures(vec![]);
        let Ok(()) = structures.walk(&library);
        structures.0
    }

    /// REQ-PTR-parser-424
    #[spec_test(REQ_PTR_parser_424)]
    fn parse_program_when_pack_mode_above_type_then_structure_has_it() {
        let source = "{attribute 'pack_mode' := '1'}
TYPE S : STRUCT a : BYTE; END_STRUCT END_TYPE";

        assert_eq!(pack_modes(source), [("S".into(), Some("1".into()))]);
    }

    #[rstest]
    #[case::none("TYPE S : STRUCT a : BYTE; END_STRUCT END_TYPE", None)]
    #[case::among_comments_and_other_pragmas(
        "{attribute 'pack_mode' := '2'}\n// The record\n{attribute 'strict'}\nTYPE S : STRUCT a : BYTE; END_STRUCT END_TYPE",
        Some("2")
    )]
    #[case::above_name(
        "TYPE\n{attribute 'pack_mode' := '4'}\nS : STRUCT a : BYTE; END_STRUCT END_TYPE",
        Some("4")
    )]
    #[case::above_struct(
        "TYPE S :\n{attribute 'pack_mode' := '8'}\nSTRUCT a : BYTE; END_STRUCT END_TYPE",
        Some("8")
    )]
    #[case::other_case(
        "{ATTRIBUTE 'Pack_Mode' := '1'}\nTYPE S : STRUCT a : BYTE; END_STRUCT END_TYPE",
        Some("1")
    )]
    #[case::union(
        "{attribute 'pack_mode' := '1'}\nTYPE S : UNION a : BYTE; END_UNION END_TYPE",
        Some("1")
    )]
    #[case::without_value(
        "{attribute 'pack_mode'}\nTYPE S : STRUCT a : BYTE; END_STRUCT END_TYPE",
        Some("")
    )]
    #[case::in_comment(
        "// {attribute 'pack_mode' := '1'}\nTYPE S : STRUCT a : BYTE; END_STRUCT END_TYPE",
        None
    )]
    #[case::on_member(
        "TYPE S : STRUCT {attribute 'pack_mode' := '1'} a : BYTE; END_STRUCT END_TYPE",
        None
    )]
    fn parse_program_when_structure_then_pack_mode_above_it(
        #[case] source: &str,
        #[case] expected: Option<&str>,
    ) {
        assert_eq!(
            pack_modes(source),
            [("S".into(), expected.map(String::from))]
        );
    }

    /// The attribute is that of the declaration it is above, and of no other.
    #[rstest]
    #[case::two_types(
        "{attribute 'pack_mode' := '1'}
TYPE P : STRUCT a : BYTE; END_STRUCT END_TYPE
TYPE S : STRUCT a : BYTE; END_STRUCT END_TYPE",
        Some("1"),
        None
    )]
    #[case::two_in_one_type(
        "TYPE
P : STRUCT a : BYTE; END_STRUCT;
{attribute 'pack_mode' := '1'}
S : STRUCT a : BYTE; END_STRUCT;
END_TYPE",
        None,
        Some("1")
    )]
    #[case::member_of_a_named_type(
        "TYPE P : STRUCT a : BYTE; END_STRUCT END_TYPE
TYPE S : STRUCT
{attribute 'pack_mode' := '1'}
p : P; END_STRUCT END_TYPE",
        None,
        None
    )]
    fn parse_program_when_two_structures_then_each_has_its_own(
        #[case] source: &str,
        #[case] first: Option<&str>,
        #[case] second: Option<&str>,
    ) {
        assert_eq!(
            pack_modes(source),
            [
                ("P".into(), first.map(String::from)),
                ("S".into(), second.map(String::from))
            ]
        );
    }

    #[rstest]
    #[case::enumeration("TYPE E : (X, Y); END_TYPE")]
    #[case::function_block("FUNCTION_BLOCK FB END_FUNCTION_BLOCK")]
    fn parse_program_when_pack_mode_above_other_declaration_then_not_on_structure(
        #[case] other: &str,
    ) {
        let source = format!(
            "{{attribute 'pack_mode' := '1'}}
{other}
TYPE S : STRUCT a : BYTE; END_STRUCT END_TYPE"
        );

        assert_eq!(pack_modes(&source), [("S".into(), None)]);
    }
}
