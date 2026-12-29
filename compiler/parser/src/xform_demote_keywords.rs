//! Demote dialect-gated keyword tokens to identifiers.
//!
//! Several words are keywords in one IEC 61131-3 dialect but valid
//! identifiers in another. The lexer always tokenises them as their keyword
//! variant; this transform "demotes" them back to [`TokenType::Identifier`]
//! when the feature that makes them keywords is not enabled, so standard
//! programs may use those words as ordinary names. The PEG parser dispatches
//! solely on `token_type`, so this rewrite is the complete mechanism that
//! hides a keyword from the grammar.
//!
//! [`apply`] is the single place that defines *which keyword demotes under
//! which flag*: each `match` arm pairs a set of keyword `TokenType`s with the
//! gate that keeps them as keywords. Two cases depend on the neighbouring
//! tokens, so they live in helpers called at the end: `TIME`, which has
//! inverted polarity ([`apply_time`]), and `EN` and `ENO`, which demote
//! wherever they name an enable input or output ([`apply_enable`]).

use crate::{
    options::CompilerOptions,
    token::{Token, TokenType},
};

/// Demote dialect-gated keyword tokens to identifiers when their feature is
/// off.
///
/// The flag-gated groups:
///
/// * **Long-time-type keywords** (`LTIME`, `LDATE`, `LTOD`, `LDT`) — demoted
///   unless `allow_long_time_types` (standardized in IEC 61131-3:2013).
/// * **Reference keywords** (`REF_TO`, `REF`, `NULL`) — demoted unless
///   `allow_ref_to`. Because the long-time types and the reference keywords are
///   now independent flags, the RuSTy dialect can enable `REF_TO` syntax while
///   keeping `LDT` etc. available as identifiers.
/// * **`REFERENCE`** — demoted unless `allow_reference_to` (TwinCAT/CODESYS
///   `REFERENCE TO`).
/// * **`POINTER`** — demoted unless `allow_pointer_to` (TwinCAT/CODESYS
///   `POINTER TO`).
/// * **OOP keywords** (`EXTENDS`, `IMPLEMENTS`, `INTERFACE`, `END_INTERFACE`,
///   `ABSTRACT`, `METHOD`, `END_METHOD`, `THIS`, `SUPER`) — demoted unless
///   `allow_fb_inheritance`.
/// * **`AND_THEN`, `OR_ELSE`** — demoted unless
///   `allow_short_circuit_operators`.
/// * **`PERSISTENT`** — demoted unless `allow_persistent_var`
///   (Beckhoff TwinCAT/CODESYS extension).
/// * **`CONTINUE`** — demoted unless `allow_continue` (standardized in
///   IEC 61131-3:2013).
/// * **`VAR_INST`** — demoted unless `allow_var_inst`.
/// * **`VAR_STAT`** — demoted unless `allow_var_stat`.
/// * **`UNION`, `END_UNION`** — demoted unless `allow_union`.
/// * **`BIT`** — demoted unless `allow_bit_type` (CODESYS/TwinCAT one-bit
///   Boolean type).
///
/// The context-sensitive `TIME` keyword is handled by [`apply_time`], and
/// `EN` and `ENO` by [`apply_enable`].
pub fn apply(tokens: &mut [Token], options: &CompilerOptions) {
    // Precompute each gate once. Demotion happens when the gate is `true`.
    let demote_time_types = !options.allow_long_time_types;
    let demote_ref = !options.allow_ref_to;
    let demote_reference = !options.allow_reference_to;
    let demote_pointer = !options.allow_pointer_to;
    let demote_oop = !options.allow_fb_inheritance;
    let demote_short_circuit = !options.allow_short_circuit_operators;
    let demote_persistent = !options.allow_persistent_var;
    let demote_continue = !options.allow_continue;
    let demote_var_inst = !options.allow_var_inst;
    let demote_var_stat = !options.allow_var_stat;
    let demote_union = !options.allow_union;
    let demote_bit = !options.allow_bit_type;

    for tok in tokens.iter_mut() {
        let demote = match tok.token_type {
            TokenType::Ltime | TokenType::Ldate | TokenType::Ltod | TokenType::Ldt => {
                demote_time_types
            }
            TokenType::RefTo | TokenType::Ref | TokenType::Null => demote_ref,
            TokenType::Reference => demote_reference,
            TokenType::Pointer => demote_pointer,
            TokenType::Extends
            | TokenType::Implements
            | TokenType::Interface
            | TokenType::EndInterface
            | TokenType::Abstract
            | TokenType::Method
            | TokenType::EndMethod
            | TokenType::Property
            | TokenType::EndProperty
            | TokenType::EndGet
            | TokenType::EndSet
            | TokenType::This
            | TokenType::Super => demote_oop,
            TokenType::AndThen | TokenType::OrElse => demote_short_circuit,
            TokenType::Persistent => demote_persistent,
            TokenType::Continue => demote_continue,
            TokenType::VarInst => demote_var_inst,
            TokenType::VarStat => demote_var_stat,
            TokenType::Union | TokenType::EndUnion => demote_union,
            TokenType::Bit => demote_bit,
            _ => false,
        };
        if demote {
            tok.token_type = TokenType::Identifier;
        }
    }

    apply_time(tokens, options);
    apply_enable(tokens, options);
}

/// Returns true if the non-whitespace token immediately before `index` has the
/// given token type (skipping over whitespace and newline tokens).
fn preceded_by(tokens: &[Token], index: usize, expected: TokenType) -> bool {
    let mut j = index;
    while j > 0 {
        j -= 1;
        if tokens[j].token_type == TokenType::Whitespace
            || tokens[j].token_type == TokenType::Newline
        {
            continue;
        }
        return tokens[j].token_type == expected;
    }
    false
}

/// Returns true if the non-whitespace token immediately after `index` has the
/// given token type (skipping over whitespace and newline tokens).
fn followed_by(tokens: &[Token], index: usize, expected: TokenType) -> bool {
    let mut j = index + 1;
    while j < tokens.len() {
        if tokens[j].token_type == TokenType::Whitespace
            || tokens[j].token_type == TokenType::Newline
        {
            j += 1;
            continue;
        }
        return tokens[j].token_type == expected;
    }
    false
}

/// Demote the `TIME` keyword token to an identifier in function contexts.
///
/// This allows `TIME()` to be parsed as a function call and `FUNCTION TIME`
/// to be parsed as a function declaration (used by OSCAT to read the PLC
/// system clock) while preserving `TIME` as a keyword for type declarations
/// (`VAR x : TIME;`) and duration literals (`TIME#5s`). Unlike the flag-gated
/// keywords above, `TIME` demotes only in specific neighbour contexts and
/// only when `allow_time_as_function_name` *is* set.
fn apply_time(tokens: &mut [Token], options: &CompilerOptions) {
    if !options.allow_time_as_function_name {
        return;
    }
    for i in 0..tokens.len() {
        if tokens[i].token_type == TokenType::Time {
            // Demote when followed by `(` (function call: `TIME()`)
            if followed_by(tokens, i, TokenType::LeftParen) {
                tokens[i].token_type = TokenType::Identifier;
                continue;
            }
            // Demote when preceded by FUNCTION keyword (declaration: `FUNCTION TIME`)
            if preceded_by(tokens, i, TokenType::Function) {
                tokens[i].token_type = TokenType::Identifier;
                continue;
            }
            // Demote when followed by `:=` (return variable assignment: `TIME := ...`)
            if followed_by(tokens, i, TokenType::Assignment) {
                tokens[i].token_type = TokenType::Identifier;
            }
        }
    }
}

/// Whether a function, function block or method declared `EN` and `ENO`.
#[derive(Default)]
struct EnableScope {
    declares_en: bool,
    declares_eno: bool,
}

/// The kind of variable section the scan is in, as far as `EN` and `ENO` care.
#[derive(Clone, Copy, PartialEq)]
enum Section {
    None,
    Input,
    Output,
    Other,
}

/// Demote `EN` and `ENO` to identifiers where they name the enable input and
/// output.
///
/// IEC 61131-3 lists `EN` and `ENO` as keywords (2003, annex C) and uses them
/// as the names of the execution control input and output that a function or
/// function block may declare (2.5.1.2, 2.5.2.1a). No grammar rule accepts the
/// keyword tokens, so this pass makes them identifiers in those uses:
///
/// * the declaration of `EN` in a `VAR_INPUT` and of `ENO` in a `VAR_OUTPUT`
///   of a function, function block or method;
/// * every later use in the POU that declared them, including its methods;
/// * a call's formal arguments `EN := ...` and `ENO => ...`;
/// * an access through an instance, `inst.EN` and `inst.ENO`.
///
/// Anywhere else they stay keywords, so the parser rejects them, unless
/// `allow_keywords_as_names` is on: then they are names everywhere.
fn apply_enable(tokens: &mut [Token], options: &CompilerOptions) {
    if options.allow_keywords_as_names {
        for tok in tokens.iter_mut() {
            if matches!(tok.token_type, TokenType::En | TokenType::Eno) {
                tok.token_type = TokenType::Identifier;
            }
        }
        return;
    }

    let mut scopes: Vec<EnableScope> = Vec::new();
    let mut section = Section::None;
    for i in 0..tokens.len() {
        let is_name = match tokens[i].token_type {
            TokenType::Function | TokenType::FunctionBlock | TokenType::Method => {
                scopes.push(EnableScope::default());
                false
            }
            TokenType::EndFunction | TokenType::EndFunctionBlock | TokenType::EndMethod => {
                scopes.pop();
                false
            }
            TokenType::VarInput => {
                section = Section::Input;
                false
            }
            TokenType::VarOutput => {
                section = Section::Output;
                false
            }
            TokenType::Var
            | TokenType::VarInOut
            | TokenType::VarTemp
            | TokenType::VarInst
            | TokenType::VarStat
            | TokenType::VarExternal
            | TokenType::VarAccess
            | TokenType::VarConfig
            | TokenType::VarGlobal => {
                section = Section::Other;
                false
            }
            TokenType::EndVar => {
                section = Section::None;
                false
            }
            TokenType::En => {
                if section == Section::Input && declares(tokens, i) {
                    if let Some(scope) = scopes.last_mut() {
                        scope.declares_en = true;
                    }
                }
                scopes.iter().any(|s| s.declares_en)
                    || (followed_by(tokens, i, TokenType::Assignment)
                        && (preceded_by(tokens, i, TokenType::LeftParen)
                            || preceded_by(tokens, i, TokenType::Comma)))
                    || preceded_by(tokens, i, TokenType::Period)
            }
            TokenType::Eno => {
                if section == Section::Output && declares(tokens, i) {
                    if let Some(scope) = scopes.last_mut() {
                        scope.declares_eno = true;
                    }
                }
                scopes.iter().any(|s| s.declares_eno)
                    || followed_by(tokens, i, TokenType::RightArrow)
                    || preceded_by(tokens, i, TokenType::Period)
            }
            _ => false,
        };
        if is_name {
            tokens[i].token_type = TokenType::Identifier;
        }
    }
}

/// Whether the token at `index`, inside a variable section, is a name being
/// declared: one that a `:` or the `,` of a name list follows.
fn declares(tokens: &[Token], index: usize) -> bool {
    followed_by(tokens, index, TokenType::Colon) || followed_by(tokens, index, TokenType::Comma)
}

#[cfg(test)]
mod tests {
    use dsl::core::{FileId, SourceSpan};
    use rstest::rstest;

    use super::apply;
    use crate::{
        options::CompilerOptions,
        token::{Token, TokenType},
        tokenize_program,
    };

    fn make_token(token_type: TokenType, text: &str) -> Token {
        Token {
            token_type,
            span: SourceSpan::default(),
            line: 1,
            col: 1,
            text: String::from(text),
        }
    }

    fn opts_default() -> CompilerOptions {
        CompilerOptions::default()
    }

    /// The Edition-3 keyword set: long-time types *and* the reference keywords
    /// stay as keywords. With the coarse edition boolean gone, that is exactly
    /// the two granular flags the Ed3 preset turns on.
    fn opts_edition3() -> CompilerOptions {
        CompilerOptions {
            allow_long_time_types: true,
            allow_ref_to: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_ref_to() -> CompilerOptions {
        CompilerOptions {
            allow_ref_to: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_reference_to() -> CompilerOptions {
        CompilerOptions {
            allow_reference_to: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_fb_inheritance() -> CompilerOptions {
        CompilerOptions {
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_persistent_var() -> CompilerOptions {
        CompilerOptions {
            allow_persistent_var: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_short_circuit() -> CompilerOptions {
        CompilerOptions {
            allow_short_circuit_operators: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_time_fn() -> CompilerOptions {
        CompilerOptions {
            allow_time_as_function_name: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_keywords_as_names() -> CompilerOptions {
        CompilerOptions {
            allow_keywords_as_names: true,
            ..CompilerOptions::default()
        }
    }

    // --- BIT: demoted unless allow_bit_type ---

    #[test]
    fn apply_when_bit_and_not_allow_bit_type_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Bit, "BIT")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "BIT");
    }

    #[test]
    fn apply_when_bit_and_allow_bit_type_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Bit, "BIT")];
        let options = CompilerOptions {
            allow_bit_type: true,
            ..CompilerOptions::default()
        };
        apply(&mut tokens, &options);
        assert_eq!(tokens[0].token_type, TokenType::Bit);
    }

    // --- Long-time-type keywords: demoted when edition3 is off ---

    #[test]
    fn apply_when_ltime_and_not_edition3_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Ltime, "LTIME")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "LTIME");
    }

    #[test]
    fn apply_when_ltime_and_edition3_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Ltime, "LTIME")];
        apply(&mut tokens, &opts_edition3());
        assert_eq!(tokens[0].token_type, TokenType::Ltime);
    }

    #[test]
    fn apply_when_ldate_and_not_edition3_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Ldate, "LDATE")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "LDATE");
    }

    #[test]
    fn apply_when_ldate_and_edition3_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Ldate, "LDATE")];
        apply(&mut tokens, &opts_edition3());
        assert_eq!(tokens[0].token_type, TokenType::Ldate);
    }

    #[test]
    fn apply_when_ltod_and_not_edition3_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Ltod, "LTOD")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "LTOD");
    }

    #[test]
    fn apply_when_ltod_and_edition3_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Ltod, "LTOD")];
        apply(&mut tokens, &opts_edition3());
        assert_eq!(tokens[0].token_type, TokenType::Ltod);
    }

    #[test]
    fn apply_when_ldt_and_not_edition3_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Ldt, "LDT")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "LDT");
    }

    #[test]
    fn apply_when_ldt_and_edition3_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Ldt, "LDT")];
        apply(&mut tokens, &opts_edition3());
        assert_eq!(tokens[0].token_type, TokenType::Ldt);
    }

    // --- Long-time-type keywords: still demoted even when allow_ref_to is set ---

    #[test]
    fn apply_when_ldt_and_allow_ref_to_then_still_demoted() {
        let mut tokens = vec![make_token(TokenType::Ldt, "LDT")];
        apply(&mut tokens, &opts_ref_to());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
    }

    #[test]
    fn apply_when_ltime_and_allow_ref_to_then_still_demoted() {
        let mut tokens = vec![make_token(TokenType::Ltime, "LTIME")];
        apply(&mut tokens, &opts_ref_to());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
    }

    // --- Reference keywords: demoted only when BOTH edition3 AND ref_to are off ---

    #[test]
    fn apply_when_ref_to_and_not_edition3_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::RefTo, "REF_TO")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "REF_TO");
    }

    #[test]
    fn apply_when_ref_to_and_edition3_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::RefTo, "REF_TO")];
        apply(&mut tokens, &opts_edition3());
        assert_eq!(tokens[0].token_type, TokenType::RefTo);
    }

    #[test]
    fn apply_when_ref_to_and_allow_ref_to_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::RefTo, "REF_TO")];
        apply(&mut tokens, &opts_ref_to());
        assert_eq!(tokens[0].token_type, TokenType::RefTo);
    }

    #[test]
    fn apply_when_ref_and_not_edition3_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Ref, "REF")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "REF");
    }

    #[test]
    fn apply_when_ref_and_edition3_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Ref, "REF")];
        apply(&mut tokens, &opts_edition3());
        assert_eq!(tokens[0].token_type, TokenType::Ref);
    }

    #[test]
    fn apply_when_ref_and_allow_ref_to_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Ref, "REF")];
        apply(&mut tokens, &opts_ref_to());
        assert_eq!(tokens[0].token_type, TokenType::Ref);
    }

    #[test]
    fn apply_when_null_and_not_edition3_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Null, "NULL")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "NULL");
    }

    #[test]
    fn apply_when_null_and_edition3_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Null, "NULL")];
        apply(&mut tokens, &opts_edition3());
        assert_eq!(tokens[0].token_type, TokenType::Null);
    }

    #[test]
    fn apply_when_null_and_allow_ref_to_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Null, "NULL")];
        apply(&mut tokens, &opts_ref_to());
        assert_eq!(tokens[0].token_type, TokenType::Null);
    }

    #[test]
    fn apply_when_non_edition3_token_then_unchanged() {
        let mut tokens = vec![make_token(TokenType::Int, "INT")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Int);
    }

    // --- REFERENCE keyword: demoted unless allow_reference_to ---

    #[test]
    fn apply_when_reference_and_flag_off_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Reference, "REFERENCE")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "REFERENCE");
    }

    #[test]
    fn apply_when_reference_and_flag_on_then_kept_as_keyword() {
        let mut tokens = vec![make_token(TokenType::Reference, "REFERENCE")];
        apply(&mut tokens, &opts_reference_to());
        assert_eq!(tokens[0].token_type, TokenType::Reference);
    }

    // --- OOP keywords: demoted unless allow_fb_inheritance ---

    const PROPERTY_KEYWORDS: [(TokenType, &str); 4] = [
        (TokenType::Property, "PROPERTY"),
        (TokenType::EndProperty, "END_PROPERTY"),
        (TokenType::EndGet, "END_GET"),
        (TokenType::EndSet, "END_SET"),
    ];

    #[test]
    fn apply_when_property_keywords_and_disabled_then_demoted_to_identifier() {
        for (token_type, text) in PROPERTY_KEYWORDS {
            let mut tokens = vec![make_token(token_type, text)];
            apply(&mut tokens, &opts_default());
            assert_eq!(tokens[0].token_type, TokenType::Identifier, "{text}");
        }
    }

    #[test]
    fn apply_when_property_keywords_and_enabled_then_stay_keywords() {
        for (token_type, text) in PROPERTY_KEYWORDS {
            let mut tokens = vec![make_token(token_type.clone(), text)];
            apply(&mut tokens, &opts_fb_inheritance());
            assert_eq!(tokens[0].token_type, token_type, "{text}");
        }
    }

    #[test]
    fn apply_when_extends_and_disabled_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Extends, "EXTENDS")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "EXTENDS");
    }

    #[test]
    fn apply_when_extends_and_enabled_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Extends, "EXTENDS")];
        apply(&mut tokens, &opts_fb_inheritance());
        assert_eq!(tokens[0].token_type, TokenType::Extends);
    }

    #[test]
    fn apply_when_implements_and_disabled_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Implements, "IMPLEMENTS")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
    }

    #[test]
    fn apply_when_implements_and_enabled_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Implements, "IMPLEMENTS")];
        apply(&mut tokens, &opts_fb_inheritance());
        assert_eq!(tokens[0].token_type, TokenType::Implements);
    }

    #[test]
    fn apply_when_interface_and_disabled_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Interface, "INTERFACE")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
    }

    #[test]
    fn apply_when_interface_and_enabled_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Interface, "INTERFACE")];
        apply(&mut tokens, &opts_fb_inheritance());
        assert_eq!(tokens[0].token_type, TokenType::Interface);
    }

    #[test]
    fn apply_when_end_interface_and_disabled_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::EndInterface, "END_INTERFACE")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
    }

    #[test]
    fn apply_when_end_interface_and_enabled_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::EndInterface, "END_INTERFACE")];
        apply(&mut tokens, &opts_fb_inheritance());
        assert_eq!(tokens[0].token_type, TokenType::EndInterface);
    }

    #[test]
    fn apply_when_abstract_and_disabled_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Abstract, "ABSTRACT")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "ABSTRACT");
    }

    #[test]
    fn apply_when_abstract_and_enabled_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Abstract, "ABSTRACT")];
        apply(&mut tokens, &opts_fb_inheritance());
        assert_eq!(tokens[0].token_type, TokenType::Abstract);
    }

    // --- AND_THEN / OR_ELSE: demoted unless allow_short_circuit_operators ---

    #[test]
    fn apply_when_and_then_and_disabled_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::AndThen, "AND_THEN")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "AND_THEN");
    }

    #[test]
    fn apply_when_and_then_and_enabled_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::AndThen, "AND_THEN")];
        apply(&mut tokens, &opts_short_circuit());
        assert_eq!(tokens[0].token_type, TokenType::AndThen);
    }

    #[test]
    fn apply_when_or_else_and_disabled_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::OrElse, "OR_ELSE")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "OR_ELSE");
    }

    #[test]
    fn apply_when_or_else_and_enabled_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::OrElse, "OR_ELSE")];
        apply(&mut tokens, &opts_short_circuit());
        assert_eq!(tokens[0].token_type, TokenType::OrElse);
    }

    // --- PERSISTENT: demoted unless allow_persistent_var ---

    #[test]
    fn apply_when_persistent_and_disabled_then_demoted_to_identifier() {
        let mut tokens = vec![make_token(TokenType::Persistent, "PERSISTENT")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "PERSISTENT");
    }

    #[test]
    fn apply_when_persistent_and_enabled_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Persistent, "PERSISTENT")];
        apply(&mut tokens, &opts_persistent_var());
        assert_eq!(tokens[0].token_type, TokenType::Persistent);
    }

    #[test]
    fn apply_when_non_short_circuit_token_then_unchanged() {
        let mut tokens = vec![make_token(TokenType::And, "AND")];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::And);
    }

    // --- TIME keyword: context-sensitive, demoted only when the flag is on ---

    #[test]
    fn apply_when_time_before_left_paren_and_enabled_then_demoted() {
        let mut tokens = vec![
            make_token(TokenType::Time, "TIME"),
            make_token(TokenType::LeftParen, "("),
        ];
        apply(&mut tokens, &opts_time_fn());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "TIME");
    }

    #[test]
    fn apply_when_time_before_hash_and_enabled_then_stays_keyword() {
        let mut tokens = vec![
            make_token(TokenType::Time, "TIME"),
            make_token(TokenType::Hash, "#"),
        ];
        apply(&mut tokens, &opts_time_fn());
        assert_eq!(tokens[0].token_type, TokenType::Time);
    }

    #[test]
    fn apply_when_time_before_semicolon_and_enabled_then_stays_keyword() {
        let mut tokens = vec![
            make_token(TokenType::Time, "TIME"),
            make_token(TokenType::Semicolon, ";"),
        ];
        apply(&mut tokens, &opts_time_fn());
        assert_eq!(tokens[0].token_type, TokenType::Time);
    }

    #[test]
    fn apply_when_time_before_left_paren_and_disabled_then_stays_keyword() {
        let mut tokens = vec![
            make_token(TokenType::Time, "TIME"),
            make_token(TokenType::LeftParen, "("),
        ];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[0].token_type, TokenType::Time);
    }

    #[test]
    fn apply_when_time_is_last_token_and_enabled_then_stays_keyword() {
        let mut tokens = vec![make_token(TokenType::Time, "TIME")];
        apply(&mut tokens, &opts_time_fn());
        assert_eq!(tokens[0].token_type, TokenType::Time);
    }

    #[test]
    fn apply_when_non_time_token_then_unchanged() {
        let mut tokens = vec![
            make_token(TokenType::Int, "INT"),
            make_token(TokenType::LeftParen, "("),
        ];
        apply(&mut tokens, &opts_time_fn());
        assert_eq!(tokens[0].token_type, TokenType::Int);
    }

    #[test]
    fn apply_when_time_after_function_and_enabled_then_demoted() {
        let mut tokens = vec![
            make_token(TokenType::Function, "FUNCTION"),
            make_token(TokenType::Whitespace, " "),
            make_token(TokenType::Time, "TIME"),
            make_token(TokenType::Whitespace, " "),
            make_token(TokenType::Colon, ":"),
        ];
        apply(&mut tokens, &opts_time_fn());
        assert_eq!(tokens[2].token_type, TokenType::Identifier);
        assert_eq!(tokens[2].text, "TIME");
    }

    #[test]
    fn apply_when_time_before_assignment_and_enabled_then_demoted() {
        let mut tokens = vec![
            make_token(TokenType::Time, "TIME"),
            make_token(TokenType::Whitespace, " "),
            make_token(TokenType::Assignment, ":="),
        ];
        apply(&mut tokens, &opts_time_fn());
        assert_eq!(tokens[0].token_type, TokenType::Identifier);
        assert_eq!(tokens[0].text, "TIME");
    }

    #[test]
    fn apply_when_time_after_function_and_disabled_then_stays_keyword() {
        let mut tokens = vec![
            make_token(TokenType::Function, "FUNCTION"),
            make_token(TokenType::Whitespace, " "),
            make_token(TokenType::Time, "TIME"),
            make_token(TokenType::Whitespace, " "),
            make_token(TokenType::Colon, ":"),
        ];
        apply(&mut tokens, &opts_default());
        assert_eq!(tokens[2].token_type, TokenType::Time);
    }

    // --- EN and ENO: names where the standard uses them ---

    /// Whether each `EN` and `ENO` in `source`, in order, is a name once the
    /// whole lexing pipeline has run.
    fn enable_names(source: &str, options: &CompilerOptions) -> Vec<bool> {
        let (tokens, _) = tokenize_program(source, &FileId::default(), options, 0, 0);
        tokens
            .iter()
            .filter(|t| t.text.eq_ignore_ascii_case("EN") || t.text.eq_ignore_ascii_case("ENO"))
            .map(|t| t.token_type == TokenType::Identifier)
            .collect()
    }

    #[rstest]
    #[case::function_block_declares_and_uses(
        "FUNCTION_BLOCK F VAR_INPUT EN : BOOL; END_VAR VAR_OUTPUT ENO : BOOL; END_VAR
         IF EN THEN ENO := FALSE; END_IF END_FUNCTION_BLOCK",
        opts_default(),
        vec![true, true, true, true]
    )]
    #[case::function_declares_and_uses(
        "FUNCTION F : INT VAR_INPUT en : BOOL := TRUE; END_VAR VAR_OUTPUT eno : BOOL; END_VAR
         F := 1; eno := en; END_FUNCTION",
        opts_default(),
        vec![true, true, true, true]
    )]
    #[case::method_declares_and_reads_block_input(
        "FUNCTION_BLOCK F VAR_INPUT EN : BOOL; END_VAR
         METHOD M VAR_OUTPUT ENO : BOOL; END_VAR ENO := EN; END_METHOD END_FUNCTION_BLOCK",
        opts_fb_inheritance(),
        vec![true, true, true, true]
    )]
    #[case::call_arguments(
        "PROGRAM P c(EN := a, x := 1, ENO => b); c(x := 1, EN := a, NOT ENO => b); END_PROGRAM",
        opts_default(),
        vec![true, true, true, true]
    )]
    #[case::instance_access(
        "PROGRAM P b := c.ENO; c.EN := TRUE; END_PROGRAM",
        opts_default(),
        vec![true, true]
    )]
    #[case::program_declares(
        "PROGRAM P VAR_INPUT EN : BOOL; END_VAR VAR_OUTPUT ENO : BOOL; END_VAR
         ENO := EN; END_PROGRAM",
        opts_default(),
        vec![false, false, false, false]
    )]
    #[case::function_block_local(
        "FUNCTION_BLOCK F VAR EN : BOOL; END_VAR EN := TRUE; END_FUNCTION_BLOCK",
        opts_default(),
        vec![false, false]
    )]
    #[case::declared_in_other_direction(
        "FUNCTION_BLOCK F VAR_OUTPUT EN : BOOL; END_VAR VAR_INPUT ENO : BOOL; END_VAR
         END_FUNCTION_BLOCK",
        opts_default(),
        vec![false, false]
    )]
    #[case::after_declaring_block_ends(
        "FUNCTION_BLOCK F VAR_INPUT EN : BOOL; END_VAR END_FUNCTION_BLOCK
         PROGRAM P EN := TRUE; END_PROGRAM",
        opts_default(),
        vec![true, false]
    )]
    #[case::structure_member(
        "TYPE S : STRUCT EN : BOOL; END_STRUCT; END_TYPE",
        opts_default(),
        vec![false]
    )]
    #[case::program_declares_and_keywords_as_names(
        "PROGRAM P VAR_INPUT EN : BOOL; END_VAR VAR_OUTPUT ENO : BOOL; END_VAR
         ENO := EN; END_PROGRAM",
        opts_keywords_as_names(),
        vec![true, true, true, true]
    )]
    #[case::structure_member_and_keywords_as_names(
        "TYPE S : STRUCT EN : BOOL; END_STRUCT; END_TYPE",
        opts_keywords_as_names(),
        vec![true]
    )]
    fn apply_when_enable_keyword_then_name_only_in_standard_use(
        #[case] source: &str,
        #[case] options: CompilerOptions,
        #[case] expected: Vec<bool>,
    ) {
        assert_eq!(enable_names(source, &options), expected);
    }
}
