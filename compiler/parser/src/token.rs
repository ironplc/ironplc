//! Provides definitions of tokens from IEC 61131-3.
use core::fmt;
use std::fmt::Debug;

use dsl::core::SourceSpan;
use logos::Logos;
/// The position of a token in a document.

#[derive(Debug)]
pub struct Token {
    /// The type of the token (what does this token represent).
    pub token_type: TokenType,
    /// The location in the source text where the token begins.
    pub span: SourceSpan,

    /// The line in the source text where the token begins.
    /// This is public only in the crate for the purpose of nice error messages.
    pub line: usize,

    /// The column in the source text where the token begins, counted in
    /// UTF-16 code units (the language server protocol's default unit).
    /// This is public only in the crate for the purpose of nice error messages.
    pub col: usize,

    /// The text that this token matched.
    pub text: String,
}

impl Token {
    pub fn describe(&self) -> String {
        format!(
            "Type: {:?}, Value: '{}', At: Ln {},Col {}",
            self.token_type,
            self.text.replace('\n', "\\n").replace('\r', "\\r"),
            self.line,
            self.col
        )
    }
}

#[cfg(feature = "trace")]
impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!(
            "Type: {:?}, Value: '{}', At: Ln {},Col {}",
            self.token_type,
            self.text.replace('\n', "\\n").replace('\r', "\\r"),
            self.line,
            self.col
        ))
    }
}

#[cfg(not(feature = "trace"))]
impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!(
            "{}",
            self.text.replace('\n', "\\n").replace('\r', "\\r"),
        ))
    }
}

#[derive(Clone, Logos, Debug, PartialEq)]
pub enum TokenType {
    #[regex(r"\r\n")]
    #[regex(r"\n")]
    #[regex(r"\f")]
    Newline,

    #[regex(r"[ \t]+")]
    Whitespace,

    // The pattern's three alternatives are, in order:
    // - `(* ... *)`, the IEC 61131-3 comment.
    // - `// ...` and `/* ... */`, which are common but not valid IEC 61131-3.
    //   We want to recognize the tokens so that we can generate meaningful
    //   errors.
    // A line comment stops before its line terminator, which lexes as the
    // usual `Newline` token, so the comment's text and span cover only the
    // comment (the LSP token length and the P0004 span are taken from them).
    //
    // The alternatives share one `#[regex]` because Clippy's
    // `duplicated_attributes` lint reports `priority = 0` repeated across
    // separate `#[regex]` attributes on one variant.
    #[regex(
        r"\(\*(?:[^*]|\*[^\)])*\*\)|//[^\r\n]*|/\*(?:[^*]|\*[^/])*\*/",
        priority = 0,
        allow_greedy = true
    )]
    Comment,

    // Grouping and other markers
    #[token("(", priority = 1)]
    LeftParen,
    #[token(")")]
    RightParen,
    #[token("{")]
    LeftBrace,
    #[token("}")]
    RightBrace,
    // Not produced directly by the lexer. Populated only by
    // `xform_collapse_pragmas` when the `allow_pragmas` dialect flag is set,
    // by collapsing a `LeftBrace ..= RightBrace` token run into one token.
    Pragma,
    #[token("[")]
    LeftBracket,
    #[token("]")]
    RightBracket,
    #[token(",")]
    Comma,
    #[token(";")]
    Semicolon,
    #[token(":")]
    Colon,
    #[token(".")]
    Period,
    #[token("..")]
    Range,

    #[token("#")]
    Hash,

    // Separate the single byte and double byte representations
    // because those have different valid prefixes.
    //
    // A `$` always takes the character after it (B.1.2.2), so `$'` and `$"`
    // are the delimiter inside the literal, and `$$` before the closing
    // delimiter is an escaped dollar. The escape is only recognised here;
    // its value is not decoded.
    #[regex(r"'([^'$]|\$[^\n])*'")]
    SingleByteString,
    #[regex(r#""([^"$]|\$[^\n])*""#)]
    DoubleByteString,

    // B.1.1 Letters, digits and identifier
    // Lower priority than any keyword.
    #[regex(r"[A-Za-z_][A-Za-z0-9_]*", priority = 1)]
    Identifier,

    // B.1.2 Constants
    #[regex(r"16#[0-9A-F][0-9A-F_]*")]
    HexDigits,
    #[regex(r"8#[0-7][0-7_]*")]
    OctDigits,
    #[regex(r"2#[0-1][0-1_]*")]
    BinDigits,
    // Omit the -/+ prefix so that real does not consume the sign (just like digits)
    #[regex(r"(?:[0-9][0-9_]*)(?:\.[0-9_]+)?(?:[eE][+-]?[0-9_]+)", priority = 1)]
    FloatingPoint,
    // Same as fixed point but without the exponential. This enables us to support
    // time values as fixed point that do not have the
    #[regex(r"(?:[0-9][0-9_]*)(?:\.[0-9_]+)", priority = 2)]
    FixedPoint,
    // We don't try to understand the literals here with complex regular expression
    // matching and precedence. Rather we identify some of the relevant constituent
    // parts and piece them together later.
    #[regex(r"[0-9][0-9_]*")]
    Digits,

    #[token("ACTION", ignore(case))]
    Action,
    #[token("END_ACTION", ignore(case))]
    EndAction,

    #[token("ARRAY", ignore(case))]
    Array,
    #[token("OF", ignore(case))]
    Of,

    #[token("AT", ignore(case))]
    At,

    #[token("CASE", ignore(case))]
    Case,
    #[token("ELSE", ignore(case))]
    Else,
    #[token("END_CASE", ignore(case))]
    EndCase,

    #[token("CONSTANT", ignore(case))]
    Constant,

    #[token("CONFIGURATION", ignore(case))]
    Configuration,
    #[token("END_CONFIGURATION", ignore(case))]
    EndConfiguration,

    #[token("EN", ignore(case))]
    En,
    #[token("ENO", ignore(case))]
    Eno,

    #[token("EXIT", ignore(case))]
    Exit,

    #[token("CONTINUE", ignore(case))]
    Continue,

    #[token("FALSE", ignore(case))]
    False,

    #[token("F_EDGE", ignore(case))]
    FEdge,

    #[token("FOR", ignore(case))]
    For,
    #[token("TO", ignore(case))]
    To,
    #[token("BY", ignore(case))]
    By,
    #[token("DO", ignore(case))]
    Do,
    #[token("END_FOR", ignore(case))]
    EndFor,

    #[token("FUNCTION", ignore(case))]
    Function,
    #[token("END_FUNCTION", ignore(case))]
    EndFunction,

    #[token("FUNCTION_BLOCK", ignore(case))]
    FunctionBlock,
    #[token("END_FUNCTION_BLOCK", ignore(case))]
    EndFunctionBlock,

    // Function-block inheritance syntax. Demoted to
    // Identifier unless `allow_fb_inheritance` is set — see
    // xform_demote_keywords.rs.
    #[token("EXTENDS", ignore(case))]
    Extends,
    #[token("IMPLEMENTS", ignore(case))]
    Implements,
    #[token("INTERFACE", ignore(case))]
    Interface,
    #[token("END_INTERFACE", ignore(case))]
    EndInterface,
    #[token("ABSTRACT", ignore(case))]
    Abstract,
    #[token("METHOD", ignore(case))]
    Method,
    #[token("END_METHOD", ignore(case))]
    EndMethod,
    // `PROPERTY ... END_PROPERTY` and the closing keywords of its accessors.
    // The accessors open with `GET` / `SET`, which stay identifiers (`SET`
    // is an ordinary input name in TwinCAT code) and are matched by text in
    // the grammar. Identifiers unless `allow_fb_inheritance` is set -- see
    // xform_demote_keywords.rs.
    #[token("PROPERTY", ignore(case))]
    Property,
    #[token("END_PROPERTY", ignore(case))]
    EndProperty,
    #[token("END_GET", ignore(case))]
    EndGet,
    #[token("END_SET", ignore(case))]
    EndSet,
    // `THIS^` / `SUPER^` -- the self-reference and base-reference forms.
    // The caret is the ordinary dereference operator. Identifiers unless
    // `allow_fb_inheritance` is set -- see xform_demote_keywords.rs.
    #[token("THIS", ignore(case))]
    This,
    #[token("SUPER", ignore(case))]
    Super,

    #[token("IF", ignore(case))]
    If,
    #[token("THEN", ignore(case))]
    Then,
    #[token("ELSIF", ignore(case))]
    Elsif,
    #[token("END_IF", ignore(case))]
    EndIf,

    #[token("INITIAL_STEP", ignore(case))]
    InitialStep,
    #[token("END_STEP", ignore(case))]
    EndStep,

    #[token("PROGRAM", ignore(case))]
    Program,
    #[token("WITH", ignore(case))]
    With,
    #[token("END_PROGRAM", ignore(case))]
    EndProgram,

    #[token("R_EDGE", ignore(case))]
    REdge,

    #[token("READ_ONLY", ignore(case))]
    ReadOnly,
    #[token("READ_WRITE", ignore(case))]
    ReadWrite,

    #[token("REPEAT", ignore(case))]
    Repeat,
    #[token("UNTIL", ignore(case))]
    Until,
    #[token("END_REPEAT", ignore(case))]
    EndRepeat,

    #[token("RESOURCE", ignore(case))]
    Resource,
    #[token("ON", ignore(case))]
    On,
    #[token("END_RESOURCE", ignore(case))]
    EndResource,

    #[token("RETAIN", ignore(case))]
    Retain,
    #[token("NON_RETAIN", ignore(case))]
    NonRetain,
    #[token("PERSISTENT", ignore(case))]
    Persistent,

    #[token("RETURN", ignore(case))]
    Return,

    #[token("STEP", ignore(case))]
    Step,

    #[token("STRUCT", ignore(case))]
    Struct,
    #[token("END_STRUCT", ignore(case))]
    EndStruct,

    #[token("UNION", ignore(case))]
    Union,
    #[token("END_UNION", ignore(case))]
    EndUnion,

    #[token("TASK", ignore(case))]
    Task,
    #[token("END_TASK", ignore(case))]
    EndTask,

    #[token("TRANSITION", ignore(case))]
    Transition,
    #[token("FROM", ignore(case))]
    From,
    #[token("END_TRANSITION", ignore(case))]
    EndTransition,

    #[token("TRUE", ignore(case))]
    True,

    #[token("TYPE", ignore(case))]
    Type,
    #[token("END_TYPE", ignore(case))]
    EndType,

    #[token("VAR", ignore(case))]
    Var,
    #[token("END_VAR", ignore(case))]
    EndVar,
    #[token("VAR_INPUT", ignore(case))]
    VarInput,
    #[token("VAR_OUTPUT", ignore(case))]
    VarOutput,
    #[token("VAR_IN_OUT", ignore(case))]
    VarInOut,
    #[token("VAR_TEMP", ignore(case))]
    VarTemp,

    // Not in IEC 61131-3; demoted unless `allow_var_inst`.
    #[token("VAR_INST", ignore(case))]
    VarInst,

    // Not in IEC 61131-3; demoted unless `allow_var_stat`.
    #[token("VAR_STAT", ignore(case))]
    VarStat,
    #[token("VAR_EXTERNAL", ignore(case))]
    VarExternal,
    #[token("VAR_ACCESS", ignore(case))]
    VarAccess,
    #[token("VAR_CONFIG", ignore(case))]
    VarConfig,
    #[token("VAR_GLOBAL", ignore(case))]
    VarGlobal,

    #[token("WHILE", ignore(case))]
    While,
    #[token("END_WHILE", ignore(case))]
    EndWhile,

    #[token("BOOL", ignore(case))]
    Bool,
    #[token("SINT", ignore(case))]
    Sint,
    #[token("INT", ignore(case))]
    Int,
    #[token("DINT", ignore(case))]
    Dint,
    #[token("LINT", ignore(case))]
    Lint,
    #[token("USINT", ignore(case))]
    Usint,
    #[token("UINT", ignore(case))]
    Uint,
    #[token("UDINT", ignore(case))]
    Udint,
    #[token("ULINT", ignore(case))]
    Ulint,
    #[token("REAL", ignore(case))]
    Real,
    #[token("LREAL", ignore(case))]
    Lreal,
    #[token("TIME", ignore(case))]
    Time,
    #[token("LTIME", ignore(case))]
    Ltime,

    // IEC 61131-3 Edition 3 (2013) reference types
    #[token("REF_TO", ignore(case))]
    RefTo,
    #[token("REF", ignore(case))]
    Ref,
    #[token("NULL", ignore(case))]
    Null,
    // Beckhoff TwinCAT / CODESYS `REFERENCE TO` reference types
    // (`--allow-reference-to`). Longest-match keeps this distinct from `REF`.
    #[token("REFERENCE", ignore(case))]
    Reference,
    // Beckhoff TwinCAT / CODESYS `POINTER TO` pointer types
    // (`--allow-pointer-to`).
    #[token("POINTER", ignore(case))]
    Pointer,

    // A date/time keyword with a short spelling (`TOD`, `DT`, `LTOD`, `LDT`)
    // writes the short one as `#[regex]`, because Clippy's
    // `duplicated_attributes` lint reports `ignore(case)` repeated across
    // separate `#[token]` attributes on one variant. For a pattern of letters
    // logos builds the same matcher, at the same priority, from either.
    #[token("DATE", ignore(case))]
    Date,
    #[token("TIME_OF_DAY", ignore(case))]
    #[regex("TOD", ignore(case))]
    TimeOfDay,
    #[token("DATE_AND_TIME", ignore(case))]
    #[regex("DT", ignore(case))]
    DateAndTime,

    // IEC 61131-3 Edition 3 (2013) long date/time types
    #[token("LDATE", ignore(case))]
    Ldate,
    #[token("LTIME_OF_DAY", ignore(case))]
    #[regex("LTOD", ignore(case))]
    Ltod,
    #[token("LDATE_AND_TIME", ignore(case))]
    #[regex("LDT", ignore(case))]
    Ldt,

    #[token("STRING", ignore(case))]
    String,
    #[token("BYTE", ignore(case))]
    Byte,
    #[token("WORD", ignore(case))]
    Word,
    #[token("DWORD", ignore(case))]
    Dword,
    #[token("LWORD", ignore(case))]
    Lword,
    #[token("WSTRING", ignore(case))]
    WString,
    /// The CODESYS/TwinCAT one-bit Boolean type. A keyword only under
    /// `allow_bit_type`; otherwise demoted to an identifier.
    #[token("BIT", ignore(case))]
    Bit,

    // B.1.3.2 Generic data types
    #[token("ANY", ignore(case))]
    Any,
    #[token("ANY_DERIVED", ignore(case))]
    AnyDerived,
    #[token("ANY_ELEMENTARY", ignore(case))]
    AnyElementary,
    #[token("ANY_MAGNITUDE", ignore(case))]
    AnyMagnitude,
    #[token("ANY_NUM", ignore(case))]
    AnyNum,
    #[token("ANY_REAL", ignore(case))]
    AnyReal,
    #[token("ANY_INT", ignore(case))]
    AnyInt,
    #[token("ANY_BIT", ignore(case))]
    AnyBit,
    #[token("ANY_STRING", ignore(case))]
    AnyString,
    #[token("ANY_DATE", ignore(case))]
    AnyDate,

    #[regex(r"%[IQM]\*", ignore(case))]
    DirectAddressIncomplete,
    /// Direct address: `%`, a location prefix, an optional size prefix, then
    /// one or more `.`-separated integers of any number of digits, each
    /// allowing a single `_` between digits (IEC 61131-3 B.1.4.1
    /// `direct_variable`, whose fields are `integer ::= digit {['_'] digit}`).
    // `[0-9]` rather than `\d`: `\d` matches any Unicode decimal digit, and
    // IEC 61131-3 defines a digit as `0`..`9`.
    #[regex(r"%[IQM][XBWDL]?[0-9](_?[0-9])*(\.[0-9](_?[0-9])*)*", ignore(case))]
    DirectAddress,
    /// Partial-access bit selector: `%X<digits>` (case-insensitive), used as
    /// `var.%Xn` to access bit `n` of an integer variable. IEC 61131-3:2013
    /// equivalent of the dialect short form `var.n`. Gated behind
    /// `--allow-partial-access-syntax`.
    #[regex(r"%[Xx]\d+")]
    PartialAccessBit,
    /// Partial-access byte selector: `%B<digits>` (case-insensitive).
    /// `var.%Bn` extracts byte `n` from an integer variable (result type BYTE).
    #[regex(r"%[Bb]\d+")]
    PartialAccessByte,
    /// Partial-access word selector: `%W<digits>` (case-insensitive).
    /// `var.%Wn` extracts word `n` from an integer variable (result type WORD).
    #[regex(r"%[Ww]\d+")]
    PartialAccessWord,
    /// Partial-access dword selector: `%D<digits>` (case-insensitive).
    /// `var.%Dn` extracts dword `n` from an integer variable (result type DWORD).
    #[regex(r"%[Dd]\d+")]
    PartialAccessDWord,
    /// Partial-access lword selector: `%L<digits>` (case-insensitive).
    /// `var.%Ln` extracts lword `n` from an integer variable (result type LWORD).
    #[regex(r"%[Ll]\d+")]
    PartialAccessLWord,

    // Expressions
    #[token("OR", ignore(case))]
    Or,
    #[token("XOR", ignore(case))]
    Xor,
    #[token("AND", ignore(case))]
    #[token("&")]
    And,
    // CODESYS/TwinCAT short-circuit boolean operators (Beckhoff/CODESYS
    // origin). Demoted to Identifier unless `allow_short_circuit_operators`
    // is set -- see xform_demote_keywords.rs.
    #[token("AND_THEN", ignore(case))]
    AndThen,
    #[token("OR_ELSE", ignore(case))]
    OrElse,
    #[token("=")]
    Equal,
    #[token("<>")]
    NotEqual,
    #[token("<")]
    Less,
    #[token(">")]
    Greater,
    #[token("<=")]
    LessEqual,
    #[token(">=")]
    GreaterEqual,
    #[token("/")]
    Div,
    #[token("*")]
    Star,
    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("MOD")]
    Mod,
    #[token("**")]
    Power,
    #[token("^")]
    Caret,
    #[token("NOT")]
    Not,

    #[token(":=")]
    Assignment,

    #[token("=>")]
    RightArrow,
}

impl TokenType {
    pub fn describe(&self) -> &'static str {
        match self {
            TokenType::Newline => "'\\n' (new line)",
            TokenType::Whitespace => "' ' (space) | '\\t' (tab)",
            TokenType::Comment => "'(* ... *)' (comment)",
            TokenType::LeftParen => "'('",
            TokenType::RightParen => "')'",
            TokenType::LeftBrace => "'{'",
            TokenType::RightBrace => "'}'",
            TokenType::Pragma => "'{ ... }' (pragma)",
            TokenType::LeftBracket => "'['",
            TokenType::RightBracket => "']'",
            TokenType::Comma => "','",
            TokenType::Semicolon => "';'",
            TokenType::Colon => "':'",
            TokenType::Period => "'.'",
            TokenType::Range => "'..' (range)",
            TokenType::Hash => "'#'",
            TokenType::SingleByteString => "'...' (single byte string)",
            TokenType::DoubleByteString => "\"...\" (double byte string)",
            TokenType::Identifier => "(identifier)",
            TokenType::HexDigits => "16#[0-9A-F][0-9A-F_]* (hexadecimal bit string)",
            TokenType::OctDigits => "8#[0-7][0-7]* (octal bit string)",
            TokenType::BinDigits => "2#[0-1][0-1]* (binary bit string)",
            TokenType::FloatingPoint => "(floating point)",
            TokenType::FixedPoint => "(fixed point)",
            TokenType::Digits => "[0-9][0-9_]* (integer)",
            TokenType::Action => "'ACTION'",
            TokenType::EndAction => "'END_ACTION'",
            TokenType::Array => "'ARRAY'",
            TokenType::Of => "'OF'",
            TokenType::At => "'AT'",
            TokenType::Case => "'CASE'",
            TokenType::Else => "'ELSE'",
            TokenType::EndCase => "'END_CASE'",
            TokenType::Constant => "'CONSTANT'",
            TokenType::Configuration => "'CONFIGURATION'",
            TokenType::EndConfiguration => "'END_CONFIGURATION'",
            TokenType::En => "'EN'",
            TokenType::Eno => "'ENO'",
            TokenType::Exit => "'EXIT'",
            TokenType::Continue => "'CONTINUE'",
            TokenType::False => "'FALSE'",
            TokenType::FEdge => "'F_EDGE'",
            TokenType::For => "'FOR'",
            TokenType::To => "'TO'",
            TokenType::By => "'BY'",
            TokenType::Do => "'DO'",
            TokenType::EndFor => "'END_FOR'",
            TokenType::Function => "'FUNCTION'",
            TokenType::EndFunction => "'END_FUNCTION'",
            TokenType::FunctionBlock => "'FUNCTION_BLOCK'",
            TokenType::EndFunctionBlock => "'END_FUNCTION_BLOCK'",
            TokenType::Extends => "'EXTENDS'",
            TokenType::Implements => "'IMPLEMENTS'",
            TokenType::Interface => "'INTERFACE'",
            TokenType::EndInterface => "'END_INTERFACE'",
            TokenType::Abstract => "'ABSTRACT'",
            TokenType::Method => "'METHOD'",
            TokenType::EndMethod => "'END_METHOD'",
            TokenType::Property => "'PROPERTY'",
            TokenType::EndProperty => "'END_PROPERTY'",
            TokenType::EndGet => "'END_GET'",
            TokenType::EndSet => "'END_SET'",
            TokenType::This => "'THIS'",
            TokenType::Super => "'SUPER'",
            TokenType::If => "'IF'",
            TokenType::Then => "'THEN'",
            TokenType::Elsif => "'ELSIF'",
            TokenType::EndIf => "'END_IF'",
            TokenType::InitialStep => "'INITIAL_STEP'",
            TokenType::EndStep => "'END_STEP'",
            TokenType::Program => "'PROGRAM'",
            TokenType::With => "'WITH'",
            TokenType::EndProgram => "'END_PROGRAM'",
            TokenType::REdge => "'R_EDGE'",
            TokenType::ReadOnly => "'READ_ONLY'",
            TokenType::ReadWrite => "'READ_WRITE'",
            TokenType::Repeat => "'REPEAT'",
            TokenType::Until => "'UNTIL'",
            TokenType::EndRepeat => "'END_REPEAT'",
            TokenType::Resource => "'RESOURCE'",
            TokenType::On => "'ON'",
            TokenType::EndResource => "'END_RESOURCE'",
            TokenType::Retain => "'RETAIN'",
            TokenType::NonRetain => "'NON_RETAIN'",
            TokenType::Persistent => "'PERSISTENT'",
            TokenType::Return => "'RETURN'",
            TokenType::Step => "'STEP'",
            TokenType::Struct => "'STRUCT'",
            TokenType::EndStruct => "'END_STRUCT'",
            TokenType::Union => "'UNION'",
            TokenType::EndUnion => "'END_UNION'",
            TokenType::Task => "'TASK'",
            TokenType::EndTask => "'END_TASK'",
            TokenType::Transition => "'TRANSITION'",
            TokenType::From => "'FROM'",
            TokenType::EndTransition => "'END_TRANSITION'",
            TokenType::True => "'TRUE'",
            TokenType::Type => "'TYPE'",
            TokenType::EndType => "'END_TYPE'",
            TokenType::Var => "'VAR'",
            TokenType::EndVar => "'END_VAR'",
            TokenType::VarInput => "'VAR_INPUT'",
            TokenType::VarOutput => "'VAR_OUTPUT'",
            TokenType::VarInOut => "'VAR_IN_OUT'",
            TokenType::VarTemp => "'VAR_TEMP'",
            TokenType::VarInst => "'VAR_INST'",
            TokenType::VarStat => "'VAR_STAT'",
            TokenType::VarExternal => "'VAR_EXTERNAL'",
            TokenType::VarAccess => "'VAR_ACCESS'",
            TokenType::VarConfig => "'VAR_CONFIG'",
            TokenType::VarGlobal => "'VAR_GLOBAL'",
            TokenType::While => "'WHILE'",
            TokenType::EndWhile => "'END_WHILE'",
            TokenType::Bool => "'BOOL'",
            TokenType::Sint => "'SINT'",
            TokenType::Int => "'INT'",
            TokenType::Dint => "'DINT'",
            TokenType::Lint => "'LINT'",
            TokenType::Usint => "'USINT'",
            TokenType::Uint => "'UINT'",
            TokenType::Udint => "'UDINT'",
            TokenType::Ulint => "'ULINT'",
            TokenType::Real => "'REAL'",
            TokenType::Lreal => "'LREAL'",
            TokenType::Time => "'TIME'",
            TokenType::Ltime => "'LTIME'",
            TokenType::RefTo => "'REF_TO'",
            TokenType::Ref => "'REF'",
            TokenType::Null => "'NULL'",
            TokenType::Reference => "'REFERENCE'",
            TokenType::Pointer => "'POINTER'",
            TokenType::Date => "'DATE' | 'D'",
            TokenType::TimeOfDay => "'TIME_OF_DAY' | 'TOD'",
            TokenType::DateAndTime => "'DATE_AND_TIME' | 'DT'",
            TokenType::Ldate => "'LDATE'",
            TokenType::Ltod => "'LTIME_OF_DAY' | 'LTOD'",
            TokenType::Ldt => "'LDATE_AND_TIME' | 'LDT'",
            TokenType::String => "'STRING'",
            TokenType::Byte => "'BYTE'",
            TokenType::Word => "'WORD'",
            TokenType::Dword => "'DWORD'",
            TokenType::Lword => "'LWORD'",
            TokenType::WString => "'WSTRING'",
            TokenType::Bit => "'BIT'",
            TokenType::Any => "'ANY'",
            TokenType::AnyDerived => "'ANY_DERIVED'",
            TokenType::AnyElementary => "'ANY_ELEMENTARY'",
            TokenType::AnyMagnitude => "'ANY_MAGNITUDE'",
            TokenType::AnyNum => "'ANY_NUM'",
            TokenType::AnyReal => "'ANY_REAL'",
            TokenType::AnyInt => "'ANY_INT'",
            TokenType::AnyBit => "'ANY_BIT'",
            TokenType::AnyString => "'ANY_STRING'",
            TokenType::AnyDate => "'ANY_DATE'",
            TokenType::DirectAddressIncomplete => "'%I*' | '%Q*' | '%M*' (incomplete address)",
            TokenType::DirectAddress => {
                "%[IQM][XBWDL]?[0-9](_?[0-9])*(\\.[0-9](_?[0-9])*)* (direct address)"
            }
            TokenType::PartialAccessBit => "'%X<n>' (partial-access bit selector)",
            TokenType::PartialAccessByte => "'%B<n>' (partial-access byte selector)",
            TokenType::PartialAccessWord => "'%W<n>' (partial-access word selector)",
            TokenType::PartialAccessDWord => "'%D<n>' (partial-access dword selector)",
            TokenType::PartialAccessLWord => "'%L<n>' (partial-access lword selector)",
            TokenType::Or => "'OR'",
            TokenType::Xor => "'XOR'",
            TokenType::And => "'AND' | '&'",
            TokenType::AndThen => "'AND_THEN'",
            TokenType::OrElse => "'OR_ELSE'",
            TokenType::Equal => "'='",
            TokenType::NotEqual => "'<>'",
            TokenType::Less => "'<'",
            TokenType::Greater => "'>'",
            TokenType::LessEqual => "'<='",
            TokenType::GreaterEqual => "'>='",
            TokenType::Div => "'/'",
            TokenType::Star => "'*'",
            TokenType::Plus => "'+'",
            TokenType::Minus => "'-'",
            TokenType::Mod => "'MOD'",
            TokenType::Power => "'**'",
            TokenType::Caret => "'^'",
            TokenType::Not => "'NOT'",
            TokenType::Assignment => "':='",
            TokenType::RightArrow => "'=>'",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileId;
    use dsl::core::SourceSpan;

    #[test]
    fn test_token_describe() {
        let token = Token {
            token_type: TokenType::Identifier,
            span: SourceSpan {
                start: 0,
                end: 5,
                file_id: FileId::new(),
            },
            line: 1,
            col: 2,
            text: "hello".to_string(),
        };
        let desc = token.describe();
        assert!(desc.contains("Identifier"));
        assert!(desc.contains("hello"));
        assert!(desc.contains("Ln 1,Col 2"));
    }

    #[test]
    fn test_token_describe_with_newlines() {
        let token = Token {
            token_type: TokenType::Newline,
            span: SourceSpan {
                start: 0,
                end: 1,
                file_id: FileId::new(),
            },
            line: 3,
            col: 1,
            text: "\n".to_string(),
        };
        let desc = token.describe();
        assert!(desc.contains("\\n"));
    }

    #[test]
    fn test_token_describe_variants() {
        use TokenType::*;
        let file_id = FileId::new();
        let span = SourceSpan {
            start: 0,
            end: 1,
            file_id,
        };
        let cases = vec![
            (Newline, "\\n"),
            (Whitespace, " "),
            (Comment, "(* comment *)"),
            (LeftParen, "("),
            (RightParen, ")"),
            (LeftBrace, "{"),
            (RightBrace, "}"),
            (Pragma, "{attribute 'qualified_only'}"),
            (LeftBracket, "["),
            (RightBracket, "]"),
            (Comma, ","),
            (Semicolon, ";"),
            (Colon, ":"),
            (Period, "."),
            (Range, ".."),
            (Hash, "#"),
            (SingleByteString, "'abc'"),
            (DoubleByteString, "\"abc\""),
            (Identifier, "ident"),
            (HexDigits, "16#A1"),
            (OctDigits, "8#77"),
            (BinDigits, "2#01"),
            (FloatingPoint, "1.23e4"),
            (FixedPoint, "1.23"),
            (Digits, "123"),
            (Action, "ACTION"),
            (EndAction, "END_ACTION"),
            (Array, "ARRAY"),
            (Of, "OF"),
            (At, "AT"),
            (Case, "CASE"),
            (Else, "ELSE"),
            (EndCase, "END_CASE"),
            (Constant, "CONSTANT"),
            (Configuration, "CONFIGURATION"),
            (EndConfiguration, "END_CONFIGURATION"),
            (En, "EN"),
            (Eno, "ENO"),
            (Exit, "EXIT"),
            (Continue, "CONTINUE"),
            (False, "FALSE"),
            (FEdge, "F_EDGE"),
            (For, "FOR"),
            (To, "TO"),
            (By, "BY"),
            (Do, "DO"),
            (EndFor, "END_FOR"),
            (Function, "FUNCTION"),
            (EndFunction, "END_FUNCTION"),
            (FunctionBlock, "FUNCTION_BLOCK"),
            (EndFunctionBlock, "END_FUNCTION_BLOCK"),
            (Extends, "EXTENDS"),
            (Implements, "IMPLEMENTS"),
            (Interface, "INTERFACE"),
            (EndInterface, "END_INTERFACE"),
            (Abstract, "ABSTRACT"),
            (Method, "METHOD"),
            (EndMethod, "END_METHOD"),
            (Property, "PROPERTY"),
            (EndProperty, "END_PROPERTY"),
            (EndGet, "END_GET"),
            (EndSet, "END_SET"),
            (This, "THIS"),
            (Super, "SUPER"),
            (If, "IF"),
            (Then, "THEN"),
            (Elsif, "ELSIF"),
            (EndIf, "END_IF"),
            (InitialStep, "INITIAL_STEP"),
            (EndStep, "END_STEP"),
            (Program, "PROGRAM"),
            (With, "WITH"),
            (EndProgram, "END_PROGRAM"),
            (REdge, "R_EDGE"),
            (ReadOnly, "READ_ONLY"),
            (ReadWrite, "READ_WRITE"),
            (Repeat, "REPEAT"),
            (Until, "UNTIL"),
            (EndRepeat, "END_REPEAT"),
            (Resource, "RESOURCE"),
            (On, "ON"),
            (EndResource, "END_RESOURCE"),
            (Retain, "RETAIN"),
            (NonRetain, "NON_RETAIN"),
            (Persistent, "PERSISTENT"),
            (Return, "RETURN"),
            (Step, "STEP"),
            (Struct, "STRUCT"),
            (EndStruct, "END_STRUCT"),
            (Union, "UNION"),
            (EndUnion, "END_UNION"),
            (Task, "TASK"),
            (EndTask, "END_TASK"),
            (Transition, "TRANSITION"),
            (From, "FROM"),
            (EndTransition, "END_TRANSITION"),
            (True, "TRUE"),
            (Type, "TYPE"),
            (EndType, "END_TYPE"),
            (Var, "VAR"),
            (EndVar, "END_VAR"),
            (VarInput, "VAR_INPUT"),
            (VarOutput, "VAR_OUTPUT"),
            (VarInOut, "VAR_IN_OUT"),
            (VarTemp, "VAR_TEMP"),
            (VarInst, "VAR_INST"),
            (VarStat, "VAR_STAT"),
            (VarExternal, "VAR_EXTERNAL"),
            (VarAccess, "VAR_ACCESS"),
            (VarConfig, "VAR_CONFIG"),
            (VarGlobal, "VAR_GLOBAL"),
            (While, "WHILE"),
            (EndWhile, "END_WHILE"),
            (Bool, "BOOL"),
            (Sint, "SINT"),
            (Int, "INT"),
            (Dint, "DINT"),
            (Lint, "LINT"),
            (Usint, "USINT"),
            (Uint, "UINT"),
            (Udint, "UDINT"),
            (Ulint, "ULINT"),
            (Real, "REAL"),
            (Lreal, "LREAL"),
            (Time, "TIME"),
            (Ltime, "LTIME"),
            (RefTo, "REF_TO"),
            (Ref, "REF"),
            (Null, "NULL"),
            (Date, "DATE"),
            (TimeOfDay, "TIME_OF_DAY"),
            (DateAndTime, "DATE_AND_TIME"),
            (String, "STRING"),
            (Byte, "BYTE"),
            (Word, "WORD"),
            (Dword, "DWORD"),
            (Lword, "LWORD"),
            (WString, "WSTRING"),
            (Bit, "BIT"),
            (Any, "ANY"),
            (AnyDerived, "ANY_DERIVED"),
            (AnyElementary, "ANY_ELEMENTARY"),
            (AnyMagnitude, "ANY_MAGNITUDE"),
            (AnyNum, "ANY_NUM"),
            (AnyReal, "ANY_REAL"),
            (AnyInt, "ANY_INT"),
            (AnyBit, "ANY_BIT"),
            (AnyString, "ANY_STRING"),
            (AnyDate, "ANY_DATE"),
            (DirectAddressIncomplete, "%I*"),
            (DirectAddress, "%I0.0"),
            (PartialAccessBit, "%X0"),
            (Or, "OR"),
            (Xor, "XOR"),
            (And, "AND"),
            (AndThen, "AND_THEN"),
            (OrElse, "OR_ELSE"),
            (Equal, "="),
            (NotEqual, "<>"),
            (Less, "<"),
            (Greater, ">"),
            (LessEqual, "<="),
            (GreaterEqual, ">="),
            (Div, "/"),
            (Star, "*"),
            (Plus, "+"),
            (Minus, "-"),
            (Mod, "MOD"),
            (Power, "**"),
            (Caret, "^"),
            (Not, "NOT"),
            (Assignment, ":="),
            (RightArrow, "=>"),
        ];
        for (token_type, text) in cases {
            let token = Token {
                token_type,
                span: span.clone(),
                line: 1,
                col: 1,
                text: text.to_string(),
            };
            let desc = token.describe();
            // Check that the variant name or text appears in the description
            assert!(
                desc.contains(&format!("{:?}", token.token_type)),
                "Missing {:?} in {}",
                token.token_type,
                desc
            );
        }
    }
}

#[cfg(test)]
mod lexer_tests {
    use super::*;
    use logos::Logos;

    #[test]
    fn tokenize_when_time_alone_then_produces_time_token() {
        let mut lex = TokenType::lexer("TIME");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::Time);
    }

    #[test]
    fn tokenize_when_time_of_day_then_produces_time_of_day_token() {
        let mut lex = TokenType::lexer("TIME_OF_DAY");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::TimeOfDay);
    }

    #[test]
    fn tokenize_when_time_followed_by_semicolon_then_produces_time_token() {
        let mut lex = TokenType::lexer("TIME;");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::Time);
    }

    #[test]
    fn tokenize_when_scientific_no_decimal_then_produces_floating_point() {
        let mut lex = TokenType::lexer("2E-3");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::FloatingPoint);
    }

    #[test]
    fn tokenize_when_scientific_positive_exponent_then_produces_floating_point() {
        let mut lex = TokenType::lexer("1.5E+2");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::FloatingPoint);
    }

    #[test]
    fn tokenize_when_scientific_no_sign_no_decimal_then_produces_floating_point() {
        let mut lex = TokenType::lexer("2E3");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::FloatingPoint);
    }

    #[test]
    fn tokenize_when_ref_to_then_produces_single_ref_to_token() {
        let mut lex = TokenType::lexer("REF_TO");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::RefTo);
        assert!(lex.next().is_none());
    }

    #[test]
    fn tokenize_when_ref_to_lowercase_then_produces_ref_to_token() {
        let mut lex = TokenType::lexer("ref_to");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::RefTo);
    }

    #[test]
    fn tokenize_when_ref_alone_then_produces_ref_token() {
        let mut lex = TokenType::lexer("REF");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::Ref);
    }

    #[test]
    fn tokenize_when_ref_paren_then_produces_ref_and_left_paren() {
        let mut lex = TokenType::lexer("REF(");
        let tok1 = lex.next().unwrap().unwrap();
        let tok2 = lex.next().unwrap().unwrap();
        assert_eq!(tok1, TokenType::Ref);
        assert_eq!(tok2, TokenType::LeftParen);
    }

    #[test]
    fn tokenize_when_null_then_produces_null_token() {
        let mut lex = TokenType::lexer("NULL");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::Null);
    }

    #[test]
    fn tokenize_when_null_lowercase_then_produces_null_token() {
        let mut lex = TokenType::lexer("null");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::Null);
    }

    #[test]
    fn tokenize_when_caret_then_produces_caret_token() {
        let mut lex = TokenType::lexer("^");
        let tok = lex.next().unwrap().unwrap();
        assert_eq!(tok, TokenType::Caret);
    }
}
