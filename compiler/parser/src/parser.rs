//! Primary parser for IEC 61131-3 language elements. The parser transforms
//! a list of tokens into objects.
//!
//! This parser makes some simplifying assumptions:
//! * there are no pragmas
//! * there are no ladder diagram or function block diagrams
//!
//! These assumptions just mean an earlier stage needs to remove/apply these
//! elements.
//!
//! Rules in the parser generally map 1:1 to the production rules in the formal
//! specification (Appendix B). Important exceptions are:
//! * parts of a parser rule name following two underscores (__) are variations
//!   on formal production rules
//! * parser rule names in all capital letters are not production rules
extern crate peg;

use dsl::core::SourceSpan;
use dsl::diagnostic::Diagnostic;
use dsl::diagnostic::Label;
use ironplc_problems::Problem;
use peg::parser;
use peg::Parse;
use peg::ParseElem;
use peg::RuleResult;

use crate::token::{Token, TokenType};
use crate::vars::*;
use ironplc_dsl::common::*;
use ironplc_dsl::configuration::*;
use ironplc_dsl::core::Id;
use ironplc_dsl::core::Located;
use ironplc_dsl::member_qualifier::{
    AccessSpecifier, MemberQualifier, MemberQualifierKind, MemberQualifiers,
};
use ironplc_dsl::sfc::*;

/// One member declared in a function block or a program, between its
/// variable blocks and its body. TwinCAT stores methods and properties in
/// file order, so the two interleave.
enum PouMember {
    Method(Box<MethodDeclaration>),
    Property(Box<PropertyDeclaration>),
}

/// Splits members into the methods and the properties the declaration
/// keeps apart, each in declaration order.
fn split_members(members: Vec<PouMember>) -> (Vec<MethodDeclaration>, Vec<PropertyDeclaration>) {
    let mut methods = Vec::new();
    let mut properties = Vec::new();
    for member in members {
        match member {
            PouMember::Method(m) => methods.push(*m),
            PouMember::Property(p) => properties.push(*p),
        }
    }
    (methods, properties)
}

/// One member prototype declared in an interface. As with
/// [`PouMember`], methods and properties interleave.
enum InterfaceMember {
    Method(Box<MethodPrototype>),
    Property(Box<PropertyPrototype>),
}
use ironplc_dsl::textual::*;
use ironplc_dsl::time::*;

// Don't use std::time::Duration because it does not allow negative values.
use time::{Date, Month, PrimitiveDateTime, Time};

/// Negates a literal constant, for the small set of literal kinds that
/// `constant()` itself already supports with a leading sign (integer, real,
/// duration). Used to collapse `ExprKind::UnaryOp(Neg, Const(c))` — the
/// shape produced when a negative literal reaches the parser through
/// `expression()`'s unary-operator handling rather than directly through
/// `constant()` — back to the same `Const` shape `constant()` alone would
/// have produced, so that e.g. `x : INT := -123;` continues to parse as a
/// plain literal and does not require `allow_constant_initializer_expressions`.
/// Returns `Err(c)` (giving the original value back) for literal kinds that
/// have no natural negation (e.g. booleans, strings), which fall through to
/// `SimpleExpr` instead.
fn negate_literal_constant(c: ConstantKind) -> Result<ConstantKind, ConstantKind> {
    match c {
        ConstantKind::IntegerLiteral(mut lit) => {
            lit.value.is_neg = !lit.value.is_neg;
            Ok(ConstantKind::IntegerLiteral(lit))
        }
        ConstantKind::RealLiteral(mut lit) => {
            lit.value = -lit.value;
            Ok(ConstantKind::RealLiteral(lit))
        }
        ConstantKind::Duration(mut lit) => {
            lit.interval = -lit.interval;
            Ok(ConstantKind::Duration(lit))
        }
        other => Err(other),
    }
}

/// A member list written against a user type name: `T := (a := 1)`. The
/// type may be a structure or a function block; the resolver decides.
fn late_resolved_members(init: StructureInitializationDeclaration) -> InitialValueAssignmentKind {
    InitialValueAssignmentKind::LateResolvedType(LateResolvedInitializer {
        type_name: init.type_name,
        initial_value: Some(LateResolvedInitialValue::Members(init.elements_init)),
    })
}

/// A value written against a user type name: `T := Red`. A qualified value
/// (`T := T#Red`) names an enumeration and is settled here; a bare
/// identifier may be an enumeration value or a named constant of any other
/// type, and the resolver decides.
fn late_resolved_or_enumerated(
    type_name: TypeName,
    value: EnumeratedValue,
) -> InitialValueAssignmentKind {
    // `Type.value` may also be a constant reached through a name (`GVL.limit`),
    // which only the resolver can tell from an enumerated value.
    if value.dotted {
        return InitialValueAssignmentKind::LateResolvedType(LateResolvedInitializer {
            type_name,
            initial_value: Some(LateResolvedInitialValue::Dotted(Box::new(value))),
        });
    }
    if value.type_name.is_some() {
        return InitialValueAssignmentKind::EnumeratedType(EnumeratedInitialValueAssignment {
            type_name,
            initial_value: Some(value),
        });
    }
    InitialValueAssignmentKind::LateResolvedType(LateResolvedInitializer {
        type_name,
        initial_value: Some(LateResolvedInitialValue::Value(value.value)),
    })
}

/// Returns the literal constant that an initializer expression denotes, if
/// it denotes one: a literal, or a literal with one leading unary minus
/// (e.g. `-123`, the shape `expression()` produces for a negative literal
/// because it routes the sign through its own unary-operator handling).
///
/// Returns `None` for everything else, including a negation that has no
/// natural literal form (`-TRUE`).
fn literal_value_of(e: &Expr) -> Option<ConstantKind> {
    match &e.kind {
        ExprKind::Const(c) => Some(c.clone()),
        ExprKind::UnaryOp(u) if u.op == UnaryOp::Neg => match &u.term.kind {
            ExprKind::Const(c) => negate_literal_constant(c.clone()).ok(),
            _ => None,
        },
        _ => None,
    }
}

/// Collapses an initializer expression to `Simple` when it is exactly a
/// literal (optionally with one leading unary minus, e.g. `-123`), and
/// otherwise keeps it as `SimpleExpr` (the constant-expression extension,
/// folded by `xform_fold_initializer_expressions`).
fn resolve_initializer_expr(type_name: TypeName, e: Expr) -> InitialValueAssignmentKind {
    match literal_value_of(&e) {
        Some(initial_value) => InitialValueAssignmentKind::Simple(SimpleInitializer {
            type_name,
            initial_value: Some(initial_value),
        }),
        None => InitialValueAssignmentKind::SimpleExpr(SimpleExprInitializer {
            type_name,
            initial_value: e,
        }),
    }
}

/// Parses a IEC 61131-3 library into object form.
pub fn parse_library(tokens: Vec<Token>) -> Result<Vec<LibraryElementKind>, Diagnostic> {
    plc_parser::library(&SliceByRef(&tokens[..]), &tokens[..]).map_err(|e| {
        let token_index = e.location;

        let expected = Vec::from_iter(e.expected.tokens()).join(" | ");
        let actual = tokens.get(token_index - 1).unwrap();

        Diagnostic::problem(
            Problem::SyntaxError,
            Label::span(
                actual.span.clone(),
                format!(
                    "Expected {}. Found text '{}' that matched token {}",
                    expected,
                    actual.text.replace('\n', "\\n").replace('\r', "\\r"),
                    actual.token_type.describe()
                ),
            ),
        )
    })
}

/// Parses a list of IEC 61131-3 statements into object form.
///
/// This is useful for parsing ST body content from PLCopen XML files
/// where only the statements (not the full POU declaration) are provided.
pub fn parse_statements(tokens: Vec<Token>) -> Result<Vec<StmtKind>, Diagnostic> {
    if tokens.is_empty() {
        return Ok(vec![]);
    }

    plc_parser::statement_list(&SliceByRef(&tokens[..]), &tokens[..]).map_err(|e| {
        let token_index = e.location;

        let expected = Vec::from_iter(e.expected.tokens()).join(" | ");
        let actual = tokens.get(token_index.saturating_sub(1)).unwrap();

        Diagnostic::problem(
            Problem::SyntaxError,
            Label::span(
                actual.span.clone(),
                format!(
                    "Expected {}. Found text '{}' that matched token {}",
                    expected,
                    actual.text.replace('\n', "\\n").replace('\r', "\\r"),
                    actual.token_type.describe()
                ),
            ),
        )
    })
}

enum StatementsOrEmpty {
    Statements(Vec<StmtKind>),
    Empty(),
}

fn flatten_statements(mut items: Vec<StatementsOrEmpty>) -> Vec<StmtKind> {
    let mut stmts = Vec::new();
    for stmt_list in items.iter_mut() {
        match stmt_list {
            StatementsOrEmpty::Statements(s) => stmts.append(s),
            StatementsOrEmpty::Empty() => {}
        }
    }
    stmts
}

enum Element {
    Struct(Id),
    Array(Vec<Expr>),
    Bit(Integer),
    PartialAccess(PartialAccessSize, Integer),
    Deref,
}

// Both variants are boxed to keep them the same (pointer) size: the
// LocatedVarInit variant carries a full InitialValueAssignmentKind
// initializer and is much larger inline than FunctionBlockInit, which
// otherwise trips clippy::large_enum_variant.
enum InstanceInitKind {
    FunctionBlockInit(Box<FunctionBlockInit>),
    LocatedVarInit(Box<LocatedVarInit>),
}

enum ProgramConfigurationKind {
    Source(ProgramConnectionSource),
    Sink(ProgramConnectionSink),
    FbTask(FunctionBlockTask),
}

/// Returns the source span covering tokens `start..end` (end exclusive).
///
/// `position!()` yields a token index, not a byte offset, so a rule that
/// wants the span of everything it matched has to map those indices back
/// through the token list -- which is why the grammar takes the token slice
/// as an argument.
fn span_of_tokens(tokens: &[Token], start: usize, end: usize) -> SourceSpan {
    match (tokens.get(start), tokens.get(end.saturating_sub(1))) {
        (Some(first), Some(last)) => SourceSpan::join(&first.span, &last.span),
        (Some(only), None) => only.span.clone(),
        _ => SourceSpan::default(),
    }
}

/// Returns the characters a character-string token denotes: the text
/// between its two delimiting quotes with its `$` escapes decoded. An
/// invalid escape is kept as written; `rule_token_string_escape` reports it.
fn unquote(text: &str, width: &StringType) -> Vec<char> {
    let inner = text
        .get(1..text.len().saturating_sub(1))
        .unwrap_or_default();
    dsl::string_escape::decode(inner, width).chars
}

/// A unit of a duration literal part, smallest first so that the derived
/// order is the order of magnitude.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DurationUnit {
    Nanoseconds,
    Microseconds,
    Milliseconds,
    Seconds,
    Minutes,
    Hours,
    Days,
}

/// One `number unit` part of a duration literal.
struct IntervalPart {
    value: FixedPoint,
    unit: DurationUnit,
    /// Whether the number was written with a fraction (`1.0`), whatever its
    /// value.
    is_fixed_point: bool,
}

/// Sums the parts of a duration literal (REQ-TL-021): the units must be in
/// strictly descending magnitude, which also rules out a repeated unit, and
/// only the last part may be written as a fixed-point number.
fn combine_interval_parts(
    first: IntervalPart,
    rest: Vec<IntervalPart>,
) -> Result<DurationLiteral, &'static str> {
    let last = rest.len();
    let mut total: Option<DurationLiteral> = None;
    let mut previous: Option<DurationUnit> = None;
    for (
        index,
        IntervalPart {
            value,
            unit,
            is_fixed_point,
        },
    ) in std::iter::once(first).chain(rest).enumerate()
    {
        if previous.is_some_and(|p| unit >= p) {
            return Err("duration units in descending order");
        }
        if index < last && is_fixed_point {
            return Err("an integer before the last duration unit");
        }
        previous = Some(unit);
        let part = match unit {
            DurationUnit::Days => DurationLiteral::days(value),
            DurationUnit::Hours => DurationLiteral::hours(value),
            DurationUnit::Minutes => DurationLiteral::minutes(value),
            DurationUnit::Seconds => DurationLiteral::seconds(value),
            DurationUnit::Milliseconds => DurationLiteral::milliseconds(value),
            DurationUnit::Microseconds => DurationLiteral::from_microseconds(value),
            DurationUnit::Nanoseconds => DurationLiteral::from_nanoseconds(value),
        };
        total = Some(match total {
            None => part,
            Some(sum) => sum.plus(part),
        });
    }
    total.ok_or("a duration")
}

/// The default implementation of the parsing traits for `[T]` expects `T` to be
/// `Copy`, as in the `[u8]` or simple enum cases. This wrapper exposes the
/// elements by `&T` reference, which is `Copy`.
pub struct SliceByRef<'a, T>(pub &'a [T]);

impl<T> Parse for SliceByRef<'_, T> {
    type PositionRepr = usize;
    fn start(&self) -> usize {
        0
    }

    fn is_eof(&self, pos: usize) -> bool {
        pos >= self.0.len()
    }

    fn position_repr(&self, pos: usize) -> usize {
        pos
    }
}

impl<'a, T: 'a> ParseElem<'a> for SliceByRef<'a, T> {
    type Element = &'a T;

    fn parse_elem(&'a self, pos: usize) -> RuleResult<&'a T> {
        match self.0[pos..].first() {
            Some(c) => RuleResult::Matched(pos + 1, c),
            None => RuleResult::Failed,
        }
    }
}

parser! {
  grammar plc_parser<'a>(tokens: &'a [Token]) for SliceByRef<'a, Token> {

    /// Rule to enable optional tracing rule for pegviz markers that makes
    /// working with the parser easier in the terminal.
    rule traced<T>(e: rule<T>) -> T =
    &(input:[t]* {
        #[cfg(any(feature = "debug", feature = "trace"))]
        println!("[PARSER INFO_START]\nNumber of parsed tokens: {}\n[PARSER INFO_STOP]\n", input.len());
        #[cfg(any(feature = "debug", feature = "trace"))]
        println!("[PEG_INPUT_START]\n{}\n[PEG_TRACE_START]", input.iter().fold(String::new(), |s1, s2| s1 + "\n" + s2.to_string().as_str()).trim_start());
    })
    e:e()? {?
        #[cfg(feature = "trace")]
        println!("[PEG_TRACE_STOP]");
        e.ok_or("")
    }

    /// Helper rule to match a particular type of token.
    rule tok(ty: TokenType) -> &'input Token = token:[t] {?
      if token.token_type == ty {
        return Ok(token);
      }
      Err(ty.describe())
    }

    rule tok_eq(ty: TokenType, val: &'static str) -> &'input Token = token:[t] {?
      if token.token_type == ty && token.text.as_str() == val {
        return Ok(token)
      }
      Err(val)
    }

    // An identifier spelled `val`, in any case. For a word that is a
    // keyword only in one position, such as a duration unit, the `S` in
    // `S=` or a property's `GET`/`SET`, and an ordinary name everywhere
    // else.
    rule contextual_keyword(val: &'static str) -> &'input Token = token:[t] {?
      if token.token_type == TokenType::Identifier && token.text.eq_ignore_ascii_case(val) {
        return Ok(token)
      }
      Err(val)
    }

    /// Helper rule to match an Identifier with the specified text
    rule id_eq(val: &str) -> &'input Token = [t if t.token_type == TokenType::Identifier && t.text.as_str() == val]

    // peg rules for making the grammar easier to work with. These produce
    // output on matching with the name of the item
    rule period() -> () = tok(TokenType::Period) ()
    rule semicolon() -> () = tok(TokenType::Semicolon) ()
    // A `;` closing a PROGRAM, FUNCTION, FUNCTION_BLOCK or METHOD header
    // before its first VAR block (e.g. `FUNCTION_BLOCK FB EXTENDS FB_Base;`)
    // is an extension: the IEC 61131-3 grammar has no terminator
    // there. The grammar accepts it unconditionally and
    // `rule_token_no_pou_header_semicolon` enforces
    // `--allow-pou-header-semicolon` (ADR-0040).
    //
    // The lookahead keeps a `;` that is not followed by a VAR block out of
    // this rule: there it is the standard empty statement that begins the
    // body, and the body rules parse it exactly as they did before.
    rule pou_header_semicolon() -> () = semicolon() &(_ var_block_keyword())
    rule var_block_keyword() -> () = (tok(TokenType::Var) / tok(TokenType::VarInput) / tok(TokenType::VarOutput) / tok(TokenType::VarInOut) / tok(TokenType::VarTemp) / tok(TokenType::VarInst) / tok(TokenType::VarStat) / tok(TokenType::VarExternal) / tok(TokenType::VarAccess) / tok(TokenType::VarGlobal) / tok(TokenType::VarConfig)) ()
    rule comma() -> () = tok(TokenType::Comma) ()
    rule whitespace() -> () = tok(TokenType::Whitespace) {} / tok(TokenType::Newline) {}

    rule comment() -> () = tok(TokenType::Comment) ()
    rule pragma() -> () = tok(TokenType::Pragma) ()
    rule _ = (whitespace() / comment() / pragma())*

    // Lists of separated items. The `periodsep`/`semisep` forms consume a
    // trailing separator; the `_no_trailing` variants and `commasep_oneplus`
    // do not, because IEC 61131-3 forbids a trailing comma in the lists that
    // use them. `commasep_oneplus` once required one, which silently made a
    // trailing comma legal everywhere it was used.
    rule periodsep<T>(x: rule<T>) -> Vec<T> = v:(x() ** (_ period() _)) _ period() {v}
    rule periodsep_oneplus_no_trailing<T>(x: rule<T>) -> Vec<T> = v:(x() ++ (_ period() _)) {v}
    rule periodsep_no_trailing<T>(x: rule<T>) -> Vec<T> = v:(x() ** (_ period() _)) {v}
    rule semisep<T>(x: rule<T>) -> Vec<T> = v:(x() ** (_ semicolon() _)) _ semicolon() {v}
    rule semisep_oneplus<T>(x: rule<T>) -> Vec<T> = v:(x() ++ (_ semicolon() _)) _ semicolon() {v}
    rule semisep_or_empty<T>(x: rule<T>) -> Vec<T> = v:(x() ** (_ semicolon() _)) _ semicolon() {v} / { vec![] }
    rule commasep_oneplus<T>(x: rule<T>) -> Vec<T> = v:(x() ++ (_ comma() _)) {v}


    pub rule library() -> Vec<LibraryElementKind> = traced(<library__impl()>)
    //pub rule library() -> Vec<LibraryElementKind> = library__impl()
    pub rule library__impl() -> Vec<LibraryElementKind> = _ decls:library_element_declaration() ** _ _ { decls.into_iter().flatten().collect() }

    // B.0 Programming model
    rule library_element_declaration() -> Vec<LibraryElementKind> =
      data_types:data_type_declaration() { data_types.into_iter().map(LibraryElementKind::DataTypeDeclaration).collect() }
      / fd:function_declaration() { vec![LibraryElementKind::FunctionDeclaration(fd)] }
      / fbd:function_block_declaration() { vec![LibraryElementKind::FunctionBlockDeclaration(fbd)] }
      / pd:program_declaration() { vec![LibraryElementKind::ProgramDeclaration(pd)] }
      / cd:configuration_declaration() { vec![LibraryElementKind::ConfigurationDeclaration(cd)] }
      / gv:global_var_declarations() { vec![LibraryElementKind::GlobalVarDeclarations(gv)] }
      / id:interface_declaration() { vec![LibraryElementKind::InterfaceDeclaration(id)] }

    // B.1.1 Letters, digits and identifier
    rule identifier() -> Id = i:tok(TokenType::Identifier) {
      Id::from(i.text.as_str())
        .with_position(i.span.clone())
    }
    // We want to be more flexible on identifiers for variable names
    // because it is common to use variable names that are reserved names.
    // The keyword keeps its position like any other identifier, so a
    // diagnostic about the name points at it rather than at 1:1.
    rule variable_identifier() -> Id = identifier() / t:(tok(TokenType::Step) / tok(TokenType::On) / tok(TokenType::REdge) / tok(TokenType::FEdge) / at_as_name()) { Id::from(t.text.as_str()).with_position(t.span.clone()) }
    // `AT` is a name only where no address follows it. `VAR AT %IX0.0 : BOOL;`
    // is the standard's located variable without a name, and the optional
    // name before a location cannot give the token back.
    rule at_as_name() -> &'input Token = t:tok(TokenType::At) !(_ (tok(TokenType::DirectAddress) / tok(TokenType::DirectAddressIncomplete))) { t }
    // A type name may carry a library prefix, as in `BROTLib.E_Blink`. The
    // prefix is kept for the source text; the analyzer checks that it names
    // the library that declares the type. A declaration names the type it
    // declares without one (see `declared_type_name`).
    rule type_name() -> TypeName = q:(q:identifier() _ tok(TokenType::Period) _ { q })? i:identifier() {
      match q {
        Some(q) => TypeName::prefixed(vec![q], i),
        None => TypeName::from_id(&i),
      }
    } / generic_type_name()
    // The name a declaration gives the type it declares, which takes no
    // library prefix.
    rule declared_type_name() -> TypeName = n:type_name() {?
      if n.prefix.is_empty() { Ok(n) } else { Err("a type name without a library prefix") }
    }

    // B.1.3.2 Generic data types - used for polymorphic function signatures
    rule generic_type_name() -> TypeName =
        t:tok(TokenType::Any) { TypeName { prefix: Vec::new(), id: Id::from("ANY").with_position(t.span.clone()) } }
        / t:tok(TokenType::AnyDerived) { TypeName { prefix: Vec::new(), id: Id::from("ANY_DERIVED").with_position(t.span.clone()) } }
        / t:tok(TokenType::AnyElementary) { TypeName { prefix: Vec::new(), id: Id::from("ANY_ELEMENTARY").with_position(t.span.clone()) } }
        / t:tok(TokenType::AnyMagnitude) { TypeName { prefix: Vec::new(), id: Id::from("ANY_MAGNITUDE").with_position(t.span.clone()) } }
        / t:tok(TokenType::AnyNum) { TypeName { prefix: Vec::new(), id: Id::from("ANY_NUM").with_position(t.span.clone()) } }
        / t:tok(TokenType::AnyReal) { TypeName { prefix: Vec::new(), id: Id::from("ANY_REAL").with_position(t.span.clone()) } }
        / t:tok(TokenType::AnyInt) { TypeName { prefix: Vec::new(), id: Id::from("ANY_INT").with_position(t.span.clone()) } }
        / t:tok(TokenType::AnyBit) { TypeName { prefix: Vec::new(), id: Id::from("ANY_BIT").with_position(t.span.clone()) } }
        / t:tok(TokenType::AnyString) { TypeName { prefix: Vec::new(), id: Id::from("ANY_STRING").with_position(t.span.clone()) } }
        / t:tok(TokenType::AnyDate) { TypeName { prefix: Vec::new(), id: Id::from("ANY_DATE").with_position(t.span.clone()) } }

    // B.1.2 Constants
    // Every literal kind records the span of the tokens it matched. Recording
    // it here, once around the whole choice, is what guarantees no kind is
    // left span-less: `Located for ExprKind` joins the spans of an
    // expression's operands, so a single span-less literal makes the whole
    // expression report position 0.
    rule constant() -> ConstantKind = start:position!() c:(
        real:real_literal() { ConstantKind::RealLiteral(real) }
        / integer:integer_literal() { ConstantKind::IntegerLiteral(integer) }
        / c:character_string_literal() { ConstantKind::CharacterString(c) }
        / duration:duration() { ConstantKind::Duration(duration) }
        / t:time_of_day() { ConstantKind::TimeOfDay(t) }
        / d:date() { ConstantKind::Date(d) }
        / date_time:date_and_time() { ConstantKind::DateAndTime(date_time) }
        / bit_string:bit_string_literal() { ConstantKind::BitStringLiteral(bit_string) }
        / boolean:boolean_literal() { ConstantKind::Boolean(boolean) }
    ) end:position!() {
        c.with_span(span_of_tokens(tokens, start, end))
    }

    // B.1.2.1 Numeric literals
    // numeric_literal omitted because it only appears in constant so we do not need to create a type for it
    // integer_literal_type is used specifically for integer literals (returns IntegerTypeName)
    rule integer_literal_type() -> IntegerTypeName =
      tok(TokenType::Sint) { IntegerTypeName::SINT }
      / tok(TokenType::Int) { IntegerTypeName::INT }
      / tok(TokenType::Dint) { IntegerTypeName::DINT }
      / tok(TokenType::Lint) { IntegerTypeName::LINT }
      / tok(TokenType::Usint) { IntegerTypeName::USINT }
      / tok(TokenType::Uint) { IntegerTypeName::UINT }
      / tok(TokenType::Udint) { IntegerTypeName::UDINT }
      / tok(TokenType::Ulint) { IntegerTypeName::ULINT }
    rule integer_literal() -> IntegerLiteral = data_type:(t:integer_literal_type() tok(TokenType::Hash) {t})? value:(bi:binary_integer() { bi.into() } / oi:octal_integer() { oi.into() } / hi:hex_integer() { hi.into() } / si:signed_integer() { si }) { IntegerLiteral { value, data_type } }
    rule signed_integer__positive() -> SignedInteger = tok(TokenType::Plus)? digits:tok(TokenType::Digits) {? SignedInteger::positive(digits.text.as_str(), digits.span.clone()) }
    rule signed_integer__negative() -> SignedInteger = sign:tok(TokenType::Minus) digits:tok(TokenType::Digits) {? SignedInteger::negative(digits.text.as_str(), SourceSpan::join(&sign.span, &digits.span)) }
    rule signed_integer() -> SignedInteger = signed_integer__positive() / signed_integer__negative()
    rule integer__string() -> &'input str = n:tok(TokenType::Digits) { n.text.as_str() }
    rule integer__string_simplified() -> String = n:integer__string() { n.to_string().chars().filter(|c| c.is_ascii_digit()).collect() }
    rule integer() -> Integer = n:tok(TokenType::Digits) {? Integer::new(n.text.as_str(), n.span.clone()) }
    rule binary_integer() -> Integer =  n:tok(TokenType::BinDigits) {? Integer::try_binary(n.text.as_str()).map(|i| Integer { span: n.span.clone(), value: i.value }) }
    rule octal_integer() -> Integer = n:tok(TokenType::OctDigits) {? Integer::try_octal(n.text.as_str()).map(|i| Integer { span: n.span.clone(), value: i.value }) }
    rule hex_integer() -> Integer = n:tok(TokenType::HexDigits) {? Integer::try_hex(n.text.as_str()).map(|i| Integer { span: n.span.clone(), value: i.value }) }
    // An unsigned integer written with a radix prefix (`2#`, `8#` or `16#`).
    rule radix_integer() -> Integer = binary_integer() / octal_integer() / hex_integer()
    // real_literal_type is used specifically for real literals (returns RealTypeName)
    rule real_literal_type() -> (RealTypeName, &'input Token) =
      t:tok(TokenType::Real) { (RealTypeName::REAL, t) }
      / t:tok(TokenType::Lreal) { (RealTypeName::LREAL, t) }
    rule real_literal() -> RealLiteral = tn:(t:real_literal_type() tok(TokenType::Hash) {t})? sign:(s:tok(TokenType::Minus) { (-1.0, s) }/ s:tok(TokenType::Plus) { (1.0, s) })? fp:(fp:tok(TokenType::FloatingPoint) {fp} / fp:tok(TokenType::FixedPoint) {fp} ){?
      // The span runs from the first token of the literal -- its type prefix,
      // else its sign, else its digits -- to the end of the digits.
      let first = tn.as_ref().map(|(_, t)| *t).or(sign.map(|(_, s)| s)).unwrap_or(fp);
      let span = SourceSpan::join(&first.span, &fp.span);
      let sign = sign.map_or(1.0, |(v, _)| v);
      RealLiteral::try_parse(fp.text.as_str(), tn.map(|(t, _)| t)).map(|node| {
        RealLiteral {
          value: node.value * sign,
          data_type: node.data_type,
          span,
        }
      })
    }
    // TODO remove the exponent rule - unused based on tokenization
    rule exponent() -> i128 = (id_eq("E") / id_eq("e")) sign:(tok(TokenType::Plus) { 1 } / tok(TokenType::Minus) { -1 })? whole:tok(TokenType::Digits) {?
      let sign: i128 = sign.unwrap_or(1);
      let value: String = whole.text.chars().filter(|c| c.is_ascii_digit()).collect();
      let value = value.as_str().parse::<i128>().map_err(|e| "not an exponent")?;
      return Ok(sign * value);
    }
    // bit_string_literal_type is used specifically for bit string literals (returns BitStringTypeName)
    rule bit_string_literal_type() -> BitStringTypeName =
      tok(TokenType::Byte) { BitStringTypeName::BYTE }
      / tok(TokenType::Word) { BitStringTypeName::WORD }
      / tok(TokenType::Dword) { BitStringTypeName::DWORD }
      / tok(TokenType::Lword) { BitStringTypeName::LWORD }
    // The specification says unsigned_integer, but there is no such rule.
    rule bit_string_literal() -> BitStringLiteral = data_type:(t:bit_string_literal_type() tok(TokenType::Hash) {t})? value:(bi:binary_integer() { bi }/ oi:octal_integer() { oi } / hi:hex_integer() { hi } / ui:integer() { ui } ) { BitStringLiteral { value, data_type } }
    rule boolean_literal() -> BooleanLiteral =
      // 1 and 0 can be a Boolean, but only with the prefix is it definitely a Boolean
      tok(TokenType::Bool) tok(TokenType::Hash) value:boolean_digit() { BooleanLiteral::new(value) }
      / tok(TokenType::Bool) tok(TokenType::Hash) tok(TokenType::True)  { BooleanLiteral::new(Boolean::True) }
      / tok(TokenType::True) { BooleanLiteral::new(Boolean::True) }
      / tok(TokenType::Bool) tok(TokenType::Hash) tok(TokenType::False) { BooleanLiteral::new(Boolean::False) }
      / tok(TokenType::False) { BooleanLiteral::new(Boolean::False) }
    rule boolean_digit() -> Boolean = n:tok(TokenType::Digits) {? match n.text.as_str() {
        "1" => Ok(Boolean::True),
        "0" => Ok(Boolean::False),
        _ => Err("0 or 1"),
      }
    }

    // B.1.2.2 Character strings
    // The literal keeps which of the two spellings the source used. A
    // declaration does not need this because its own STRING/WSTRING keyword
    // says the width, but a literal in a statement body has no such keyword.
    // The span covers the optional type prefix as well as the quoted text,
    // the same range `constant()` assigns, so a literal's span means one
    // thing wherever the literal appears.
    rule character_string_literal() -> CharacterStringLiteral = single_byte_character_string() / double_byte_character_string()
    rule single_byte_character_string() -> CharacterStringLiteral = start:position!() (tok(TokenType::String) tok(TokenType::Hash))? t:tok(TokenType::SingleByteString) end:position!() {
      CharacterStringLiteral {
        value: unquote(&t.text, &StringType::String),
        width: StringType::String,
        span: span_of_tokens(tokens, start, end),
      }
    }
    rule double_byte_character_string() -> CharacterStringLiteral = start:position!() (tok(TokenType::WString) tok(TokenType::Hash))? t:tok(TokenType::DoubleByteString) end:position!() {
      CharacterStringLiteral {
        value: unquote(&t.text, &StringType::WString),
        width: StringType::WString,
        span: span_of_tokens(tokens, start, end),
      }
    }

    // B.1.2.3 Time literals
    // Omitted and subsumed into constant.

    // B.1.2.3.1 Duration
    // Duration separators and units are case insensitive, so they are
    // matched with contextual_keyword.
    // See specs/design/time-literals.md — REQ-TL-011.
    pub rule duration() -> DurationLiteral = start:position!() width:duration_prefix() tok(TokenType::Hash) s:(tok(TokenType::Minus))? i:interval() end:position!() {
      let span = span_of_tokens(tokens, start, end);
      let interval = match s {
        Some(sign) => i.interval * -1,
        None => i.interval,
      };
      DurationLiteral {
        span,
        interval,
        width,
      }
    }
    // The prefix names the type: `LTIME#` is an LTIME, `TIME#` and `T#` a
    // TIME. `contextual_keyword("T")` matches a bare identifier, so it comes
    // last and cannot shadow the keyword forms.
    rule duration_prefix() -> TemporalWidth = tok(TokenType::Time) { TemporalWidth::Short } / tok(TokenType::Ltime) { TemporalWidth::Long } / contextual_keyword("T") { TemporalWidth::Short }
    // One or more `number unit` parts, with an optional `_` between parts
    // (REQ-TL-020 to 022); `combine_interval_parts` checks their order. The
    // token transform `xform_split_duration_units` has already split a unit
    // from the digits the lexer glued to it (`m30s`).
    rule interval() -> DurationLiteral = first:interval_part() rest:(contextual_keyword("_")? p:interval_part() { p })* {?
      combine_interval_parts(first, rest)
    }
    rule interval_part() -> IntervalPart =
      fp:tok(TokenType::FixedPoint) unit:duration_unit() {?
        Ok(IntervalPart { value: FixedPoint::parse(fp.text.as_str())?, unit, is_fixed_point: true })
      }
      / i:integer() unit:duration_unit() {
        IntervalPart { value: i.into(), unit, is_fixed_point: false }
      }
    // `ms` must come before `m`, or `100ms` would read as minutes.
    rule duration_unit() -> DurationUnit =
      contextual_keyword("ms") { DurationUnit::Milliseconds }
      / contextual_keyword("d") { DurationUnit::Days }
      / contextual_keyword("h") { DurationUnit::Hours }
      / contextual_keyword("m") { DurationUnit::Minutes }
      / contextual_keyword("s") { DurationUnit::Seconds }
      / contextual_keyword("us") { DurationUnit::Microseconds }
      / contextual_keyword("ns") { DurationUnit::Nanoseconds }
    rule fixed_point() -> FixedPoint =
      fp:tok(TokenType::FixedPoint) {?
        FixedPoint::parse(fp.text.as_str())
      }
      / i:integer() {?
        Ok(i.into())
    }

    // 1.2.3.2 Time of day and date
    rule time_of_day() -> TimeOfDayLiteral = width:time_of_day_prefix() tok(TokenType::Hash) d:daytime() { TimeOfDayLiteral::new(d).with_width(width) }
    rule time_of_day_prefix() -> TemporalWidth = tok(TokenType::TimeOfDay) { TemporalWidth::Short } / tok(TokenType::Ltod) { TemporalWidth::Long }
    // The seconds are fixed point, and their fraction is part of the value:
    // `TOD#10:00:00.250` is 250 ms past ten. `Time` holds nanoseconds, so a
    // fraction finer than that is truncated; the stored count truncates
    // further, to the type's own unit (ADR-0025).
    //
    // The seconds may be left out (`TOD#12:30`), a vendor extension that
    // `rule_token_no_time_of_day_without_seconds` diagnoses unless its flag
    // is set (ADR-0040); the value then has no seconds.
    rule daytime() -> Time = h:day_hour() tok(TokenType::Colon) m:day_minute() s:(tok(TokenType::Colon) s:day_second() { s })? {?
      let (second, nanosecond) = match s {
        Some(s) => (u8::try_from(s.whole).map_err(|e| "second")?, s.nanoseconds()),
        None => (0, 0),
      };
      Time::from_hms_nano(
        h.try_into().map_err(|e| "hour")?,
        m.try_into().map_err(|e| "min")?,
        second,
        nanosecond,
      ).map_err(|e| "time")
    }
    rule day_hour() -> Integer = integer()
    rule day_minute() -> Integer = integer()
    rule day_second() -> FixedPoint = fixed_point()
    rule date() -> DateLiteral = width:date_prefix() tok(TokenType::Hash) d:date_literal() { DateLiteral::new(d).with_width(width) }
    rule date_prefix() -> TemporalWidth = tok(TokenType::Date) { TemporalWidth::Short } / tok(TokenType::Ldate) { TemporalWidth::Long } / contextual_keyword("D") { TemporalWidth::Short }
    rule date_literal() -> Date = y:year() tok(TokenType::Minus) m:month() tok(TokenType::Minus) d:day() {?
      let y = y.value;
      let m = Month::try_from(<dsl::common::Integer as TryInto<u8>>::try_into(m).map_err(|e| "month")?).map_err(|e| "month")?;
      let d = d.value;
      Date::from_calendar_date(y.try_into().map_err(|e| "year")?, m, d.try_into().map_err(|e| "date")?).map_err(|e| "date")
    }
    rule year() -> Integer = i:integer() { i }
    rule month() -> Integer = i:integer() { i }
    rule day() -> Integer = i:integer() { i }
    rule date_and_time() -> DateAndTimeLiteral = width:date_and_time_prefix() tok(TokenType::Hash) d:date_literal() tok(TokenType::Minus) t:daytime() { DateAndTimeLiteral::new(PrimitiveDateTime::new(d, t)).with_width(width) }
    rule date_and_time_prefix() -> TemporalWidth = tok(TokenType::DateAndTime) { TemporalWidth::Short } / tok(TokenType::Ldt) { TemporalWidth::Long }

    // B.1.3 Data types
    // This should match generic_type_name, but that's unnecessary because
    // these are all just identifiers
    rule data_type_name() -> TypeName = non_generic_type_name()
    rule non_generic_type_name() -> TypeName = et:elementary_type_name() { et } / derived_type_name()

    // B.1.3.1 Elementary data types
    // The type name keeps the span of the keyword it was written as.
    rule elementary_type_name() -> TypeName = start:position!() et:(
      numeric_type_name()
      / date_type_name()
      / bit_string_type_name()
      / tok(TokenType::String) { ElementaryTypeName::STRING }
      / tok(TokenType::WString) { ElementaryTypeName::WSTRING }
      / tok(TokenType::Time) { ElementaryTypeName::TIME }
      / tok(TokenType::Ltime) { ElementaryTypeName::LTIME }
      / tok(TokenType::Bit) { ElementaryTypeName::BIT }
    ) end:position!() {
      let mut type_name: TypeName = et.into();
      type_name.id = type_name.id.with_position(span_of_tokens(tokens, start, end));
      type_name
    }
    rule numeric_type_name() -> ElementaryTypeName = integer_type_name() / real_type_name()
    rule integer_type_name() -> ElementaryTypeName = signed_integer_type_name() / unsigned_integer_type_name()
    rule signed_integer_type_name() -> ElementaryTypeName = tok(TokenType::Sint) { ElementaryTypeName::SINT }  / tok(TokenType::Int) { ElementaryTypeName::INT } / tok(TokenType::Dint) { ElementaryTypeName::DINT } / tok(TokenType::Lint) { ElementaryTypeName::LINT }
    rule unsigned_integer_type_name() -> ElementaryTypeName = tok(TokenType::Usint) { ElementaryTypeName::USINT }  / tok(TokenType::Uint) { ElementaryTypeName::UINT } / tok(TokenType::Udint) { ElementaryTypeName::UDINT } / tok(TokenType::Ulint) { ElementaryTypeName::ULINT }
    rule real_type_name() -> ElementaryTypeName = tok(TokenType::Real) { ElementaryTypeName::REAL } / tok(TokenType::Lreal) { ElementaryTypeName::LREAL }
    rule date_type_name() -> ElementaryTypeName = tok(TokenType::Date) { ElementaryTypeName::DATE } / tok(TokenType::Ldate) { ElementaryTypeName::LDATE } / tok(TokenType::TimeOfDay) { ElementaryTypeName::TimeOfDay } / tok(TokenType::Ltod) { ElementaryTypeName::LTimeOfDay } / tok(TokenType::DateAndTime) { ElementaryTypeName::DateAndTime } / tok(TokenType::Ldt) { ElementaryTypeName::LDateAndTime }
    rule bit_string_type_name() -> ElementaryTypeName = tok(TokenType::Bool) { ElementaryTypeName::BOOL } / tok(TokenType::Byte) { ElementaryTypeName::BYTE } / tok(TokenType::Word) { ElementaryTypeName::WORD } / tok(TokenType::Dword) { ElementaryTypeName::DWORD } / tok(TokenType::Lword) { ElementaryTypeName::LWORD }

    // B.1.3.2 - Generic type names are implemented above in generic_type_name() rule

    // B.1.3.3
    // TODO review this section for missing rules
    // All of these are aliases for identifiers, which means the single_element_type_name will just match first
    // I've left in just in case the definition changes.
    rule derived_type_name() -> TypeName = single_element_type_name() / array_type_name() / structure_type_name() / string_type_name()
    rule single_element_type_name() -> TypeName = simple_type_name() / subrange_type_name() / enumerated_type_name()
    rule simple_type_name() -> TypeName = type_name()
    rule subrange_type_name() -> TypeName = type_name()
    rule enumerated_type_name() -> TypeName = type_name()
    rule array_type_name() -> TypeName = type_name()
    rule structure_type_name() -> TypeName = type_name()
    rule data_type_declaration() -> Vec<DataTypeDeclarationKind> = tok(TokenType::Type) _ declarations:semisep(<type_declaration()>) _ tok(TokenType::EndType) { declarations }
    /// the type_declaration also bring in from single_element_type_declaration so that we can match in an order
    /// that identifies the type
    rule type_declaration() -> DataTypeDeclarationKind =
      s:string_type_declaration() { DataTypeDeclarationKind::String(s) }
      / s:string_type_declaration__parenthesis() { DataTypeDeclarationKind::String(s) }
      / a:array_type_declaration() { DataTypeDeclarationKind::Array(a) }
      / subrange:subrange_type_declaration__with_range() { DataTypeDeclarationKind::Subrange(subrange) }
      / structure_type_declaration__with_constant()
      / enumerated:enumerated_type_declaration__with_value() { DataTypeDeclarationKind::Enumeration(enumerated) }
      / simple:simple_type_declaration__with_constant() { DataTypeDeclarationKind::Simple(simple )}
      / type_name:declared_type_name() _ tok(TokenType::Colon) _ syntax:ref_to_keyword() _ ref_target:ref_to_target() {
        DataTypeDeclarationKind::Reference(ReferenceDeclaration {
          type_name,
          target: ref_target,
          syntax,
        })
      }
      // A simple type without an initializer whose base is an elementary
      // type. The base is a keyword, so unlike `identifier : identifier`
      // below this is not ambiguous.
      / simple:simple_type_declaration__without_value() { DataTypeDeclarationKind::Simple(simple) }
      // The remaining are structure, enumerated and simple without an initializer
      // These all have the general form of
      //    `identifier : identifier`
      // and so are ambiguous.
      / ambiguous:structure_or_enumerated_or_simple_type_declaration__without_value() { DataTypeDeclarationKind::LateBound(ambiguous) }
    // Union of structure_type_declaration, enumerated_type_declaration and
    // simple_type_declaration all without any initializer. These types all
    // look the same
    rule structure_or_enumerated_or_simple_type_declaration__without_value() -> LateBoundDeclaration = data_type_name:declared_type_name() _ tok(TokenType::Colon) _ base_type_name:type_name() {
      LateBoundDeclaration {
        data_type_name,
        base_type_name,
      }
    }
    // A type default is an expression after an elementary base type (`TYPE
    // MyInt : UDINT := C;`), as a variable initializer is. After a user type
    // name only a literal: `MyInt : Other := Value` is an enumeration
    // declaration to the alternative before this one.
    rule simple_type_declaration__with_constant() -> SimpleDeclaration = type_name:declared_type_name() _ tok(TokenType::Colon) _ spec_and_init:(simple_spec_init__elementary_with_expression() / simple_spec_init__with_constant()) {
      SimpleDeclaration {
        type_name,
        spec_and_init,
      }
    }
    rule simple_type_declaration__without_value() -> SimpleDeclaration = type_name:declared_type_name() _ tok(TokenType::Colon) _ base:elementary_type_name() {
      SimpleDeclaration {
        type_name,
        spec_and_init: InitialValueAssignmentKind::Simple(SimpleInitializer {
          type_name: base,
          initial_value: None,
        }),
      }
    }
    rule simple_spec_init() -> InitialValueAssignmentKind = type_name:simple_specification() _ tok(TokenType::Assignment) _ e:expression() {?
      // A value written `Type#value` is an enumerated value, not a constant
      // expression: rejected here, so that the declaration is read by the
      // rule that takes an enumerated initial value.
      if matches!(e.kind, ExprKind::EnumeratedValue(_)) {
        return Err("a constant expression initializer");
      }
      // A bare literal parses as ExprKind::Const via expression() too (it's
      // one of its own alternatives), so this single rule handles both the
      // standard literal-only case and the constant-expression dialect
      // extension (e.g. PI/180.0) without ambiguity — trying constant()
      // first and falling back to expression() doesn't work here because
      // constant() greedily matches a leading literal and stops, without
      // backtracking, leaving a trailing operator unconsumed. See
      // allow_constant_initializer_expressions and
      // xform_fold_initializer_expressions, which folds SimpleExpr back to
      // Simple or diagnoses it.
      Ok(resolve_initializer_expr(type_name, e))
    } / type_name:simple_specification() {
      InitialValueAssignmentKind::Simple(SimpleInitializer {
        type_name,
        initial_value: None,
      })
    }
    // An elementary type with a value written as an expression: the shape a
    // variable declaration and a type default share.
    //
    // A bare literal parses as ExprKind::Const via expression() too (it's
    // one of its own alternatives), so this one rule handles both the
    // standard literal-only case and the constant-expression extension
    // (e.g. PI/180.0) — see allow_constant_initializer_expressions and
    // xform_fold_initializer_expressions, which folds SimpleExpr back to
    // Simple or diagnoses it.
    //
    // An elementary type name is a keyword, so its value cannot be an
    // enumerated value: a bare identifier (`UDINT := C`) can only name a
    // constant, and is kept as a constant expression for the fold to
    // substitute, or to diagnose when the name is not a constant (P4038).
    rule simple_spec_init__elementary_with_expression() -> InitialValueAssignmentKind = et:elementary_type_name() _ tok(TokenType::Assignment) _ e:expression() {
      resolve_initializer_expr(et, e)
    }
    // For simple types, they are inherently unambiguous because simple types are keywords (e.g. INT)
    rule simple_spec_init__with_constant() -> InitialValueAssignmentKind = type_name:simple_specification() _ tok(TokenType::Assignment) _ constant:constant() {
      InitialValueAssignmentKind::Simple(SimpleInitializer {
        type_name,
        initial_value: Some(constant),
      })
    }
    rule simple_specification() -> TypeName = et:elementary_type_name() { et } / simple_type_name()
    rule subrange_type_declaration__with_range() -> SubrangeDeclaration = type_name:declared_type_name() _ tok(TokenType::Colon) _ spec:subrange_spec_init__with_range() {
      SubrangeDeclaration {
        type_name,
        spec: spec.0,
        default: spec.1,
      }
    }
    rule subrange_spec_init__with_range() -> (SubrangeSpecificationKind, Option<IntegerLiteral>) = spec:subrange_specification__with_range() _ default:(tok(TokenType::Assignment) _ def:subrange_default() { def })? {
      (spec, default)
    }
    // The standard takes a signed integer. One written with its type
    // (`INT#3`), in any radix, is an extension that
    // rule_typed_subrange_default_allowed gates.
    rule subrange_default() -> IntegerLiteral
      = &(integer_literal_type() tok(TokenType::Hash)) typed:integer_literal() { typed }
      / value:signed_integer() { IntegerLiteral { value, data_type: None } }
    // An integer type keyword followed by `(` can only start a subrange, so
    // trying this ahead of the elementary type alternatives changes no other
    // declaration's meaning.
    rule subrange_spec_init__inline() -> InitialValueAssignmentKind = subrange:subrange_spec_init__with_range() {
      InitialValueAssignmentKind::Subrange(SubrangeInitialValueAssignment { spec: subrange.0, initial_value: subrange.1 })
    }
    rule subrange_specification__with_range() -> SubrangeSpecificationKind
      = spec:subrange_specification__inline() { SpecificationKind::Inline(spec) }
    rule subrange_specification__inline() -> SubrangeSpecification
      = type_name:integer_type_name() _ tok(TokenType::LeftParen) _ subrange:subrange_type_range() _ tok(TokenType::RightParen) { SubrangeSpecification{ type_name, subrange } }
    rule integer_ref() -> IntegerRef = i:integer() { IntegerRef::Literal(i) } / id:identifier() { IntegerRef::Constant(Box::new(ConstantRef::bare(id))) }
    rule signed_integer_ref() -> SignedIntegerRef = si:signed_integer() { SignedIntegerRef::Literal(si) } / id:identifier() { SignedIntegerRef::Constant(Box::new(ConstantRef::bare(id))) }
    // A bound may also be a radix integer (`16#0F`), an extension that
    // rule_token_radix_subrange_bound gates. It is unsigned, so it is never
    // negative.
    rule subrange_bound() -> SignedIntegerRef = signed_integer_ref() / value:radix_signed_integer() { SignedIntegerRef::Literal(value) }
    // An integer written with its type, which is a CASE label or a bound of
    // one under an extension that rule_typed_case_label_allowed gates. A bit
    // string has no sign.
    rule typed_integer() -> TypedInteger
      = type_name:integer_literal_type() tok(TokenType::Hash) value:(radix_signed_integer() / signed_integer()) { TypedInteger { type_name: type_name.into(), value } }
      / type_name:bit_string_literal_type() tok(TokenType::Hash) value:(radix_signed_integer() / signed_integer__unsigned()) { TypedInteger { type_name: type_name.into(), value } }
    rule radix_signed_integer() -> SignedInteger = value:radix_integer() { SignedInteger { value, is_neg: false } }
    rule signed_integer__unsigned() -> SignedInteger = value:integer() { SignedInteger { value, is_neg: false } }
    rule case_label_bound() -> SignedIntegerRef = typed:typed_integer() { SignedIntegerRef::Typed(Box::new(typed)) } / subrange_bound()
    rule case_label_range() -> Subrange = start:case_label_bound() _ tok(TokenType::Range) _ end:case_label_bound() { Subrange{start, end} }
    // An array bound may also be a constant expression (`N - 1`, `(N - 1)`),
    // an extension that xform_resolve_constant_expressions evaluates and gates
    // under allow_constant_type_params. A bound that is a whole literal or
    // name keeps its plain form, so only what follows decides: the expression
    // is tried only when the plain bound is not followed by `..`, `,` or `]`.
    // A name through a GVL (`GVL.cLimit`, `GVL.cLimit - 1`) is such an
    // expression. Subrange types and CASE labels do not take expressions.
    rule array_subrange() -> Subrange = start:array_lower_bound() _ tok(TokenType::Range) _ end:array_upper_bound() { Subrange{start, end} }
    rule array_lower_bound() -> SignedIntegerRef
      = b:subrange_bound() &(_ tok(TokenType::Range)) { b }
      / e:expression() { SignedIntegerRef::Expression(Box::new(e)) }
    rule array_upper_bound() -> SignedIntegerRef
      = b:subrange_bound() &(_ (tok(TokenType::Comma) / tok(TokenType::RightBracket))) { b }
      / e:expression() { SignedIntegerRef::Expression(Box::new(e)) }
    // A subrange type's bound may also name a constant through the global
    // variable list (GVL) that declares it (`UINT(1..GVL.cLimit)`), as
    // TwinCAT accepts: TcUnit's GVL_TcUnit uses it. A CASE label's subrange
    // does not, as whether TwinCAT accepts the form there is not known.
    rule subrange_type_range() -> Subrange = start:subrange_type_bound() _ tok(TokenType::Range) _ end:subrange_type_bound() { Subrange{start, end} }
    rule subrange_type_bound() -> SignedIntegerRef = gvl:identifier() _ tok(TokenType::Period) _ name:identifier() {
      SignedIntegerRef::Constant(Box::new(ConstantRef { list: Some(gvl), name }))
    } / subrange_bound()

    rule enumerated_type_declaration__with_value() -> EnumerationDeclaration =
      type_name:declared_type_name() _ tok(TokenType::Colon) _ spec:enumerated_specification() _ underlying_type:enum_underlying_type()? _ tok(TokenType::Assignment) _ def:enumerated_value() {
        EnumerationDeclaration {
          type_name,
          spec_init: EnumeratedSpecificationInit {
            spec,
            default: Some(def),
            underlying_type,
          },
        }
      }
      / type_name:declared_type_name() _ tok(TokenType::Colon) _ values:enumerated_specification__only_values() _ underlying_type:enum_underlying_type()? _ default:(tok(TokenType::Assignment) _ d:enumerated_value() { d })? {
        EnumerationDeclaration {
          type_name,
          spec_init: EnumeratedSpecificationInit {
            spec: EnumeratedSpecificationKind::values(values),
            default,
            underlying_type,
          },
        }
      }
    rule enumerated_spec_init__with_value() -> (EnumeratedSpecificationKind, EnumeratedValue) = spec:enumerated_specification() _ tok(TokenType::Assignment) _ def:enumerated_value() {
      (spec, def)
    }
    rule enumerated_spec_init() -> EnumeratedSpecificationInit = spec:enumerated_specification() _ default:(tok(TokenType::Assignment) _ d:enumerated_value() { d })? {
      EnumeratedSpecificationInit {
        spec,
        default,
        underlying_type: None,
      }
    }
    rule enumerated_specification__only_values() -> Vec<EnumeratedValue>  =
      tok(TokenType::LeftParen) _ v:enumerated_value_decl() ++ (_ tok(TokenType::Comma) _) _ tok(TokenType::RightParen) { v }
    rule enumerated_specification() -> EnumeratedSpecificationKind  =
      tok(TokenType::LeftParen) _ v:enumerated_value_decl() ++ (_ tok(TokenType::Comma) _) _ tok(TokenType::RightParen) { EnumeratedSpecificationKind::values(v) }
      / name:enumerated_type_name() { SpecificationKind::Named(name) }
    // Uses variable_identifier() rather than a bare identifier() so that
    // reserved-but-commonly-used-as-a-name keywords (ON, STEP, R_EDGE,
    // F_EDGE) are also valid enum member names, matching the same
    // carve-out variable_identifier() already provides for VAR
    // declarations (see #300, "Feature/reserved variables").
    rule enumerated_value() -> EnumeratedValue = enumerated_value__dotted() / enumerated_value__undotted()
    // `Type#value` or a bare `value`.
    rule enumerated_value__undotted() -> EnumeratedValue = type_name:(name:enumerated_type_name() tok(TokenType::Hash) { name })? value:variable_identifier() { EnumeratedValue {type_name, value, dotted: false, explicit_value: None} }
    // TwinCAT/CODESYS spell a qualified enumerated value `Type.value`. This is
    // only tried where an enumerated value is referenced (an initial value, a
    // TYPE default, an array initializer, a CASE label), where there is no
    // variable reference for the dot to be confused with. In an expression it
    // is read as a variable, and the analyzer decides which it is
    // (`xform_resolve_late_bound_expr_kind`). A member
    // declaration names a value, so it never takes this form. The type may
    // carry a library prefix (`Lib.Type.value`). Each spelling is its own
    // alternative because a prefixed `type_name()` would take `Type.value`
    // for `Lib.Type` and leave no value.
    rule enumerated_value__dotted() -> EnumeratedValue =
      lib:identifier() _ tok(TokenType::Period) _ ty:identifier() _ tok(TokenType::Period) _ value:variable_identifier() {
        EnumeratedValue { type_name: Some(TypeName::prefixed(vec![lib], ty)), value, dotted: true, explicit_value: None }
      }
      / ty:identifier() _ tok(TokenType::Period) _ value:variable_identifier() {
        EnumeratedValue { type_name: Some(TypeName::from_id(&ty)), value, dotted: true, explicit_value: None }
      }
    // The `Type#VALUE` spelling only. Unlike `enumerated_value()`, this
    // cannot match a bare identifier, so a caller in a position that also
    // accepts a variable reference can tell the unambiguous case apart from
    // the one that has to be resolved later.
    rule enumerated_value__qualified() -> EnumeratedValue = name:enumerated_type_name() tok(TokenType::Hash) value:variable_identifier() { EnumeratedValue {type_name: Some(name), value, dotted: false, explicit_value: None} }
    // CODESYS/TwinCAT (also standard as of IEC 61131-3:2013) explicit
    // per-member enum value, e.g. `Type_UNDEFINED := 0, Type_ANY,
    // Type_BOOL` -- only a member *declaration* can carry an explicit
    // value; `enumerated_value()` itself (used for references: defaults,
    // case labels, expressions) is unchanged.
    rule enumerated_value_decl() -> EnumeratedValue = ev:enumerated_value__undotted() explicit:(_ tok(TokenType::Assignment) _ si:signed_integer() { si })? {
      EnumeratedValue { explicit_value: explicit, ..ev }
    }
    // CODESYS/TwinCAT enum base-type suffix, e.g. `(A, B) BYTE;` --
    // overrides the automatic count/value-based sizing.
    rule enum_underlying_type() -> ElementaryTypeName = integer_type_name() / bit_string_type_name()
    rule array_type_declaration() -> ArrayDeclaration = type_name:declared_type_name() _ tok(TokenType::Colon) _ spec_and_init:array_spec_init() {
      ArrayDeclaration {
        type_name,
        spec: spec_and_init.spec,
        init: spec_and_init.initial_values,
      }
    }
    rule array_spec_init() -> ArrayInitialValueAssignment = spec:array_specification() _ init:(tok(TokenType::Assignment) _ a:array_initialization() { a })? {
      ArrayInitialValueAssignment {
        spec,
        initial_values: init.unwrap_or_default()
      }
    }
    // A named array type with an initializer, `x : Triple := [1, 2, 3]`.
    // Only an array takes a bracketed initializer, so the parser settles the
    // kind here rather than leaving a placeholder for the type resolver
    // (ADR-0050). Without `:=` the name is ambiguous and takes the
    // late-resolved path like every other bare user type name.
    / type_name:array_type_name() _ tok(TokenType::Assignment) _ a:array_initialization() {
      ArrayInitialValueAssignment {
        spec: SpecificationKind::Named(type_name),
        initial_values: a
      }
    }
    rule array_specification() -> ArraySpecificationKind = subranges:array_subranges() { SpecificationKind::Inline(subranges) }
    rule array_subranges() -> ArraySubranges = tok(TokenType::Array) _ tok(TokenType::LeftBracket) _ bounds:array_bounds() _ tok(TokenType::RightBracket) _ tok(TokenType::Of) _ element:(
        ref_to:ref_to_keyword() _ type_name:array_element_type__referenceable() { (Some(ref_to), type_name) }
        / type_name:array_element_type() { (None, type_name) }
      ) {
      let (ref_to, type_name) = element;
      ArraySubranges { bounds, type_name, ref_to }
    }
    // `*` for each dimension is a variable-length array, which
    // rule_variable_length_array gates and places. No vendor documents a
    // list that mixes `*` with stated bounds, so none is accepted.
    rule array_bounds() -> ArrayBounds
      = stars:variable_bound() ++ (_ tok(TokenType::Comma) _) { ArrayBounds::Variable(stars) }
      / ranges:array_subrange() ** (_ tok(TokenType::Comma) _ ) { ArrayBounds::Fixed(ranges) }
    rule variable_bound() -> VariableBound = star:tok(TokenType::Star) { VariableBound { span: star.span.clone() } }
    // The length delimiter comes from string_length_spec() so that the array
    // element type accepts the same spellings as every other string position
    // -- standard `STRING[n]` brackets and the `STRING(n)` parenthesis
    // extension, the latter gated by rule_token_no_paren_string_length.
    //
    //
    // A subrange spelled in place (`UINT(1..10)`) is a dialect extension
    // that rule_array_subrange_element_allowed gates (ADR-0040). An integer
    // type keyword followed by `(` can only start a subrange, so trying it
    // first changes no other element type's meaning. A reference element
    // (`REF_TO T`) names its target, so it takes no subrange.
    rule array_element_type() -> ArrayElementType =
      spec:subrange_specification__inline() { ArrayElementType::Subrange(spec) }
      / array_element_type__referenceable()
    rule array_element_type__referenceable() -> ArrayElementType =
      tok:tok(TokenType::String) length:(_ l:string_length_spec() { l })? { ArrayElementType::String(StringSpecification { width: StringType::String, length, keyword_span: tok.span.clone() }) }
      / tok:tok(TokenType::WString) length:(_ l:string_length_spec() { l })? { ArrayElementType::WString(StringSpecification { width: StringType::WString, length, keyword_span: tok.span.clone() }) }
      / tn:non_generic_type_name() { ArrayElementType::Named(tn) }
    rule array_initialization() -> Vec<ArrayInitialElementKind> = tok(TokenType::LeftBracket) _ init:array_initial_elements() ** (_ tok(TokenType::Comma) _ ) _ tok(TokenType::RightBracket) { init }
    rule array_initial_elements() -> ArrayInitialElementKind = size:integer() _ tok(TokenType::LeftParen) _ ai:array_initial_element()? _ tok(TokenType::RightParen) { ArrayInitialElementKind::repeated(size, ai) } / array_initial_element()
    rule array_initial_element() -> ArrayInitialElementKind = c:constant() { ArrayInitialElementKind::Constant(c) } / e:enumerated_value() { ArrayInitialElementKind::EnumValue(e) } / s:structure_initialization() { ArrayInitialElementKind::Structure(s) } / a:array_initialization() { ArrayInitialElementKind::Array(a) }
    rule structure_type_declaration__with_constant() -> DataTypeDeclarationKind =
      type_name:declared_type_name() _ tok(TokenType::Colon) _ decl:structure_declaration() {
        DataTypeDeclarationKind::Structure(StructureDeclaration {
          type_name,
          ..decl
        })
      }
      / type_name:declared_type_name() _ tok(TokenType::Colon) _ init:initialized_structure__without_ambiguous() {
        DataTypeDeclarationKind::StructureInitialization(StructureInitializationTypeDeclaration {
          type_name,
          init,
        })
      }
    // structure_specification - covered in structure_type_declaration because that avoids
    // an intermediate object that doesn't know the type name
    rule initialized_structure() -> StructureInitializationDeclaration = type_name:structure_type_name() _ init:(tok(TokenType::Assignment) _ i:structure_initialization() {i})? {
      StructureInitializationDeclaration {
        type_name,
        elements_init: init.unwrap_or_default(),
      }
    }
    /// Same as initialized_structure but requires an initializer. Without the
    /// initializer, this is ambiguous with simple and enumeration initialization
    /// declarations.
    rule initialized_structure__without_ambiguous() -> StructureInitializationDeclaration = type_name:structure_type_name() _ tok(TokenType::Assignment) _ init:structure_initialization() {
      StructureInitializationDeclaration {
        type_name,
        elements_init: init,
      }
    }
    rule structure_declaration() -> StructureDeclaration = tok(TokenType::Struct) _ elements:semisep_oneplus(<structure_element_declaration()>) _ tok(TokenType::EndStruct) {
      StructureDeclaration {
        // Requires a value but we don't know the name until one level up
        type_name: TypeName::from(""),
        elements,
        layout: MemberLayout::Sequential,
      }
    }
    // A UNION is only a named type: the UNION and END_UNION tokens reach
    // the parser only with --allow-union (the keywords demote otherwise).
    / tok(TokenType::Union) _ elements:semisep_oneplus(<union_element_declaration()>) _ tok(TokenType::EndUnion) {
      StructureDeclaration {
        type_name: TypeName::from(""),
        elements,
        layout: MemberLayout::Overlapping,
      }
    }
    rule structure_element_declaration() -> StructureElementDeclaration = name:structure_element_name() _ address:incompl_location()? _ tok(TokenType::Colon) _ init:(
      arr:array_spec_init() { InitialValueAssignmentKind::Array(arr) }
      // handle the initial value
      / subrange_spec_init__inline()
      / i:initialized_structure__without_ambiguous() { late_resolved_members(i) }
      / spec_init:enumerated_spec_init__with_value() {
        match spec_init.0 {
          SpecificationKind::Named(id) => late_resolved_or_enumerated(id, spec_init.1),
          SpecificationKind::Inline(values) => {
            InitialValueAssignmentKind::EnumeratedValues(
              EnumeratedValuesInitializer {
                values: values.values,
                // TODO initial value
                initial_value: None,
            })
          },
        }
      }
      / string_spec__with_expression()
      / str_init:single_byte_string_spec() { InitialValueAssignmentKind::String(str_init) }
      / str_init:double_byte_string_spec() { InitialValueAssignmentKind::String(str_init) }
      / simple_spec_init__with_constant()
      / simple_or_enumerated_or_subrange_ambiguous_struct_spec_init()
    ) {
        StructureElementDeclaration {
          name,
          address,
          init,
        }
    }
    // The address of a structure's element is an extension that
    // rule_structure_member_address_allowed gates. No toolchain is known to
    // take one on a union's element.
    rule union_element_declaration() -> StructureElementDeclaration = !(structure_element_name() _ tok(TokenType::At)) element:structure_element_declaration() { element }
    rule structure_element_name() ->Id = identifier()
    rule structure_initialization() -> Vec<StructureElementInit> = tok(TokenType::LeftParen) _ elems:structure_element_initialization() ** (_ tok(TokenType::Comma) _) _ tok(TokenType::RightParen) { elems }
    // `constant()` and a qualified `Type#VALUE` are grammatically a strict
    // subset of `expression()` (e.g. a bare identifier is a valid, but
    // truncated, match for `pDevice^.Delta`) -- the trailing lookahead
    // requires them to consume the *entire* value (immediately followed by
    // the list terminator) before winning the choice, so a genuinely richer
    // expression like a dereference-then-member-access chain falls through
    // to the `expression()` alternative instead of matching only its first
    // identifier and leaving `^.Delta` unconsumed.
    //
    // A *bare* identifier is a different problem: `(x := g)` is one token in
    // a position that accepts both an enumerated value and a variable
    // reference, and no lookahead can separate them, because nothing here
    // distinguishes them -- no type or variable declaration is in scope yet.
    // Rather than pick one and be wrong half the time, record the ambiguity
    // as `LateBound`; `xform_resolve_late_bound_expr_kind` resolves it once
    // declarations are known. A qualified `Type#VALUE` needs no such help.
    rule structure_element_initialization() -> StructureElementInit = name:structure_element_name() _ tok(TokenType::Assignment) _ init:(c:constant() &(_ (tok(TokenType::Comma) / tok(TokenType::RightParen))) { StructInitialValueAssignmentKind::Constant(c) } / ev:enumerated_value__qualified() &(_ (tok(TokenType::Comma) / tok(TokenType::RightParen))) { StructInitialValueAssignmentKind::EnumeratedValue(ev) } / v:variable_identifier() &(_ (tok(TokenType::Comma) / tok(TokenType::RightParen))) { StructInitialValueAssignmentKind::LateBound(LateBound { value: v }) } / ai:array_initialization() { StructInitialValueAssignmentKind::Array(ai) } / si:structure_initialization() {StructInitialValueAssignmentKind::Structure(si)} / ex:expression() { StructInitialValueAssignmentKind::Expression(ex) }) {
      StructureElementInit {
        name,
        init,
      }
    }

    // Union of simple_spec_init and enumerated_spec_init rules. In some cases, these both
    // reduce to identifier [':=' identifier] and are inherently ambiguous. To work around
    // this, combine this to check for the unambiguous cases first, later reducing to
    // the ambiguous case that we resolve later.
    //
    // There is still value in trying to disambiguate early because it allows us to use
    // the parser definitions.
    rule simple_or_enumerated_or_subrange_ambiguous_struct_spec_init() -> InitialValueAssignmentKind = subrange_spec_init__inline()
    / simple_spec_init__elementary_with_expression()
    / s:simple_type_name() _ tok(TokenType::Assignment) _ e:expression() {?
      // A user type name takes the same expression shapes, except that a
      // bare identifier (no operators) is rejected here (backtracking to
      // the enumerated_specification alternative below) because
      // `identifier := identifier` is inherently ambiguous between "alias
      // of a simple type initialized from a named constant" and "enum type
      // with an enum value default". The parser does not decide: the
      // alternative below records the value for the type resolver
      // (ADR-0050). A value written `Type#value` is an enumerated value,
      // which that alternative also takes.
      if matches!(
        e.kind,
        ExprKind::Variable(_) | ExprKind::LateBound(_) | ExprKind::EnumeratedValue(_)
      ) {
        Err("ambiguous with enumerated value initializer")
      } else {
        Ok(resolve_initializer_expr(s, e))
      }
    } / spec:enumerated_specification() _ tok(TokenType::Assignment) _ init:enumerated_value() {
      // An inline enumeration is unambiguous. A named type with a value is
      // only unambiguous when the value is qualified; a bare identifier may
      // as well be a named constant for an alias, so the resolver decides.
      match spec {
        SpecificationKind::Named(name) => late_resolved_or_enumerated(name, init),
        SpecificationKind::Inline(values) => {
          InitialValueAssignmentKind::EnumeratedValues(EnumeratedValuesInitializer {
            values: values.values,
            initial_value: Some(init),
          })
        }
      }
    } / tok(TokenType::LeftParen) _ values:enumerated_value_decl() ** (_ tok(TokenType::Comma) _ ) _ tok(TokenType::RightParen) _  init:(tok(TokenType::Assignment) _ i:enumerated_value() {i})? {
      // An enumerated_specification defined by enum values is unambiguous because
      // the parenthesis are not valid simple_specification. Members are
      // declarations, so they may carry explicit values as they may with an
      // initial value in the alternative above.
      InitialValueAssignmentKind::EnumeratedValues(EnumeratedValuesInitializer {
        values,
        initial_value: init,
      })
    } / et:elementary_type_name() {
      // An identifier that is an elementary_type_name s unambiguous because these are
      // reserved keywords
      InitialValueAssignmentKind::Simple(SimpleInitializer {
        type_name: et,
        initial_value: None,
      })
    }/ i:type_name() {
      // What remains is ambiguous and the devolves to a single identifier because the prior
      // cases have captures all cases with a value. This can be simple, enumerated or struct
      InitialValueAssignmentKind::LateResolvedType(LateResolvedInitializer::bare(i))
    }
    rule string_type_name() -> TypeName = type_name()
    // The standard's grammar accepts either delimiter for a string type
    // declaration's default, and the declared width governs, so the literal
    // takes the declared width rather than the one its delimiter spelled.
    rule string_type_declaration() -> StringDeclaration = type_name:declared_type_name() _ tok(TokenType::Colon) _ width:(tok(TokenType::String) { StringType::String } / tok(TokenType::WString) { StringType::WString }) _ tok(TokenType::LeftBracket) _ length:string_length(TokenType::RightBracket) _ tok(TokenType::RightBracket) _ init:(tok(TokenType::Assignment) _ str:character_string_literal() {str})? {
      StringDeclaration {
        type_name,
        length,
        init: init.map(|lit| CharacterStringLiteral { width: width.clone(), ..lit }),
        width,
      }
    }
    rule string_type_declaration__parenthesis() -> StringDeclaration = type_name:declared_type_name() _ tok(TokenType::Colon) _ width:(tok(TokenType::String) { StringType::String } / tok(TokenType::WString) { StringType::WString }) _ tok(TokenType::LeftParen) _ length:string_length(TokenType::RightParen) _ tok(TokenType::RightParen) _ init:(tok(TokenType::Assignment) _ str:character_string_literal() {str})? {
      StringDeclaration {
        type_name,
        length,
        init: init.map(|lit| CharacterStringLiteral { width: width.clone(), ..lit }),
        width,
      }
    }

    // B.1.4 Variables
    rule variable() -> Variable =
      d:direct_variable() { Variable::Direct(d) }
      / symbolic_variable:symbolic_variable() { symbolic_variable.into() }
    //rule symbolic_variable() -> SymbolicVariableKind =
    //  multi_element_variable()
    //  / name:variable_name() { SymbolicVariableKind::Named(NamedVariable{name}) }
    // OOP extension: `THIS^` / `SUPER^`. The caret is mandatory in a
    // variable reference -- `THIS` and `SUPER` are pointers to an instance in
    // the dialects that define them, and `THIS` alone is a value, which
    // `primary_expression` parses. Optional whitespace/comments are accepted
    // between the keyword and the caret, since nothing in the
    // grammar joins them into
    // one token. The `This`/`Super` tokens only reach the parser when
    // `allow_fb_inheritance` is set (they demote to identifiers otherwise),
    // so this rule is gated at the token level.
    rule self_ref() -> SelfRefVariable =
      t:tok(TokenType::This) _ c:tok(TokenType::Caret) {
        SelfRefVariable { kind: SelfRefKind::This, position: SourceSpan::join(&t.span, &c.span) }
      }
      / super_ref()
    rule super_ref() -> SelfRefVariable = t:tok(TokenType::Super) _ c:tok(TokenType::Caret) {
      SelfRefVariable { kind: SelfRefKind::Super, position: SourceSpan::join(&t.span, &c.span) }
    }
    rule symbolic_variable_head() -> SymbolicVariableKind =
      s:self_ref() { SymbolicVariableKind::SelfRef(s) }
      / name:variable_identifier() { SymbolicVariableKind::Named(NamedVariable { name }) }
    rule symbolic_variable_element() -> Element =
      tok(TokenType::Period) _ n:integer() { Element::Bit(n) }
      / tok(TokenType::Period) _ pa:tok(TokenType::PartialAccessBit) {? Integer::new(&pa.text[2..], SourceSpan::default()).map(Element::Bit) }
      / tok(TokenType::Period) _ pa:tok(TokenType::PartialAccessByte) {? Integer::new(&pa.text[2..], SourceSpan::default()).map(|i| Element::PartialAccess(PartialAccessSize::Byte, i)) }
      / tok(TokenType::Period) _ pa:tok(TokenType::PartialAccessWord) {? Integer::new(&pa.text[2..], SourceSpan::default()).map(|i| Element::PartialAccess(PartialAccessSize::Word, i)) }
      / tok(TokenType::Period) _ pa:tok(TokenType::PartialAccessDWord) {? Integer::new(&pa.text[2..], SourceSpan::default()).map(|i| Element::PartialAccess(PartialAccessSize::DWord, i)) }
      / tok(TokenType::Period) _ pa:tok(TokenType::PartialAccessLWord) {? Integer::new(&pa.text[2..], SourceSpan::default()).map(|i| Element::PartialAccess(PartialAccessSize::LWord, i)) }
      / tok(TokenType::Period) _ id:variable_identifier() { Element::Struct(id) }
      / sub:subscript_list() { Element::Array(sub) }
      // A caret is only a dereference *within* the chain -- a trailing one is
      // the deref operator, handled by `unary_expression`.
      / tok(TokenType::Caret) &(_ (tok(TokenType::LeftBracket) / tok(TokenType::Period))) { Element::Deref }
    // IEC 61131-3 is free-format, so each element in the chain may be
    // separated from what precedes it by whitespace or a comment: `s . x`,
    // `refs [0]` and `THIS^ .count` are the same variable references as their
    // tight spellings. See https://github.com/ironplc/ironplc/issues/1437.
    rule symbolic_variable() -> SymbolicVariableKind = head:symbolic_variable_head() elements:(_ e:symbolic_variable_element() { e })* {
      // Start from whatever the head matched (a plain name, or THIS^/SUPER^)
      let mut head = head;

      // Then consume additional items
      for elem in elements {
        match elem {
            Element::Struct(st) => {
              head = SymbolicVariableKind::Structured(StructuredVariable{
                record: Box::new(head),
                field: st,
              });
            },
            Element::Array(arr) => {
              head = SymbolicVariableKind::Array(ArrayVariable{
                  subscripted_variable: Box::new(head),
                  subscripts: arr
                });
            },
            Element::Bit(idx) => {
              head = SymbolicVariableKind::BitAccess(BitAccessVariable{
                variable: Box::new(head),
                index: idx,
              });
            },
            Element::PartialAccess(size, idx) => {
              head = SymbolicVariableKind::PartialAccess(PartialAccessVariable{
                variable: Box::new(head),
                size,
                index: idx,
              });
            },
            Element::Deref => {
              head = SymbolicVariableKind::Deref(DerefVariable{
                variable: Box::new(head),
              });
            },
        }
      }

      head
    }
    rule variable_name() -> Id = variable_identifier()

    // B.1.4.1 Directly represented variables
    // There is no location_prefix or size_prefix rule because it would be ambiguous when the % prefix normally
    // resolved ambiguity. Therefore, the lexer matches the entire direct variable.
    pub rule direct_variable() -> AddressAssignment = t:tok(TokenType::DirectAddress) {?
      AddressAssignment::try_from(t.text.as_str()).map(|address| address.with_position(t.span.clone()))
    }
    // B.1.4.2 Multi-element variables
    // TODO support these
    //rule multi_element_variable() -> SymbolicVariableKind =
    //  av:array_variable() {
    //    SymbolicVariableKind::Array(av)
    //  }
    //  / sv:structured_variable() {
    //    // TODO this is clearly wrong
    //    SymbolicVariableKind::Structured(StructuredVariable{ record: Box::new(sv.0), field: sv.1 })
    //  }
    //rule array_variable() -> ArrayVariable = variable:subscripted_variable() subscripts:subscript_list() {
    //    ArrayVariable {
    //      variable: Box::new(variable),
    //      subscripts,
    //    }
    //  }
    rule subscripted_variable() -> SymbolicVariableKind = symbolic_variable()
    rule subscript_list() -> Vec<Expr> = tok(TokenType::LeftBracket) _ list:subscript()++ (_ tok(TokenType::Comma) _) _ tok(TokenType::RightBracket) { list }
    rule subscript() -> Expr = expression()
    rule structured_variable() -> (SymbolicVariableKind, Id) = r:record_variable() _ tok(TokenType::Period) _ f:field_selector() { (r, f) }
    rule record_variable() -> SymbolicVariableKind = symbolic_variable()
    rule field_selector() -> Id = identifier()

    // B.1.4.3 Declarations and initialization
    // `VAR_INPUT CONSTANT` (TwinCAT/CODESYS) is parsed unconditionally;
    // `--allow-input-constant` gates it after parsing (ADR-0040).
    rule input_declarations() -> Vec<VarDeclarations> = tok(TokenType::VarInput) _ qualifier:(tok(TokenType::Constant) { DeclarationQualifier::Constant } / retention_qualifier())? _ declarations:semisep_or_empty(<input_declaration()>) _ tok(TokenType::EndVar) {
      VarDeclarations::with(declarations, qualifier.unwrap_or(DeclarationQualifier::Unspecified))
    }
    rule input_declaration() -> VarDeclarations =
      edges:edge_declaration() { VarDeclarations::Inputs(edges) }
      / vars:var_init_decl() {
        let vars: Vec<VarDecl> = vars.into_iter().map(|v| v.into_var_decl(VariableType::Input)).collect();
        VarDeclarations::Inputs(vars)
      }
    // An edge input is a `VAR_INPUT` like any other, in its place among the
    // block's inputs, marked with the edge it detects. The standard's grammar
    // takes only `BOOL` here; any other type name is accepted so that the
    // analyzer can say what is wrong (P4112) rather than report a syntax
    // error at the qualifier.
    rule edge_declaration() -> Vec<VarDecl> = names:var1_list() _ tok(TokenType::Colon) _ init:edge_input_type() _ edge:(tok(TokenType::REdge) { EdgeDirection::Rising } / tok(TokenType::FEdge) { EdgeDirection::Falling }) {
      names.into_iter().map(|name| {
        let mut decl = UntypedVarDecl { name, location: None, initializer: init.clone() }.into_var_decl(VariableType::Input);
        decl.edge = Some(edge);
        decl
      }).collect()
    }
    rule edge_input_type() -> InitialValueAssignmentKind =
      et:elementary_type_name() { InitialValueAssignmentKind::simple_uninitialized(et) }
      / i:type_name() { InitialValueAssignmentKind::LateResolvedType(LateResolvedInitializer::bare(i)) }
    // We have to first handle the special case of enumeration or fb_name without an initializer
    // because these share the same syntax. We only know the type after trying to resolve the
    // type name.
    //
    // Do not add a rule here that decides at parse time that a bare type name
    // names a function block. One existed (`fb_name_decl`) and was removed: it
    // cannot be sound, because whether an identifier is a function-block type
    // is not knowable until declarations are resolved. That is precisely why
    // the `LateResolvedType` placeholder and
    // `xform_resolve_late_bound_type_initializer` exist -- the ambiguity is
    // deferred to the analyzer on purpose.
    rule var_init_decl() -> Vec<UntypedVarDecl> = located_var1_init_decl() / structured_var_init_decl__without_ambiguous() / string_var_declaration() / array_var_init_decl() / ref_to_var_init_decl() / fb_call_style_var_decl() / string_var_declaration() / var1_init_decl__with_ambiguous_struct()
    // Extension: a located variable (complete or
    // incomplete/wildcard address) declared inside an otherwise plain
    // VAR/VAR_INPUT/VAR_OUTPUT block, instead of requiring its own
    // dedicated located_var_declarations()/incompl_located_var_declarations()
    // block. Singular (one name), matching the existing dedicated-block
    // rules' shape — a shared address across multiple names wouldn't make
    // sense. See allow_mixed_located_var_declarations.
    rule located_var1_init_decl() -> Vec<UntypedVarDecl> = name:variable_name() _ loc:(location() / incompl_location()) _ tok(TokenType::Colon) _ init:(arr:array_spec_init() { InitialValueAssignmentKind::Array(arr) } / simple_or_enumerated_or_subrange_ambiguous_struct_spec_init()) {
      vec![UntypedVarDecl {
        name,
        location: Some(loc),
        initializer: init,
      }]
    }
    rule var1_init_decl__with_ambiguous_struct() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ init:(a:simple_or_enumerated_or_subrange_ambiguous_struct_spec_init()) {
      // Each of the names variables has is initialized in the same way. Here we flatten initialization
      names.into_iter().map(|name| {
        UntypedVarDecl {
          location: None,
          name,
          initializer: init.clone(),
        }
      }).collect()
    }

    rule var1_list() -> Vec<Id> = names:variable_name() ++ (_ tok(TokenType::Comma) _) { names }
    rule array_var_init_decl() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ init:array_spec_init() {
      names.into_iter().map(|name| {
        UntypedVarDecl {
          location: None,
          name,
          initializer: InitialValueAssignmentKind::Array(init.clone()),
        }
      }).collect()
    }
    rule structured_var_init_decl() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ init_struct:initialized_structure()  {
      names.into_iter().map(|name| {
        UntypedVarDecl {
          location: None,
          name,
          initializer: late_resolved_members(init_struct.clone()),
        }
      }).collect()
    }
    rule structured_var_init_decl__without_ambiguous() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ init_struct:initialized_structure__without_ambiguous() {
      names.into_iter().map(|name| {
        UntypedVarDecl {
          location: None,
          name,
          initializer: late_resolved_members(init_struct.clone()),
        }
      }).collect()
    }
    rule fb_name() -> Id = i:identifier() { i }
    // CODESYS/TwinCAT FB instance declaration with a call-style
    // initialization parameter list (`FB_Type(args)`, no `:=`), using the
    // same positional-or-named shape as an ordinary FB call -- e.g.
    // `comm : FB_Comm(retries := 3, THIS);`. In CODESYS these arguments are
    // passed to the function block's constructor (FB_init method), which is
    // a distinct construct from the `:= (member := value)` member-init form
    // -- hence a distinct AST node (InitialValueAssignmentKind::
    // FunctionBlockCall), not a flag on FunctionBlockInitialValueAssignment.
    //
    // Requires the parens unconditionally (not optional) so this rule can
    // never match a bare "name : Type;" declaration -- that continues to
    // flow through the existing late-bound-resolution fallback unchanged. No
    // ordering hazard: every earlier alternative in var_init_decl() requires
    // its own mandatory leading token (ARRAY, REF_TO, STRING/WSTRING, or a
    // literal `:=`) and fails outright (not a partial match) on a bare type
    // name followed by `(`.
    rule fb_call_style_var_decl() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ type_name:function_block_type_name() _ params:fb_call_style_init_params() {
      names.into_iter().map(|name| {
        UntypedVarDecl {
          location: None,
          name,
          initializer: InitialValueAssignmentKind::FunctionBlockCall(FunctionBlockCallInitializer { type_name: type_name.clone(), params: params.clone() }),
        }
      }).collect()
    }
    rule fb_call_style_init_params() -> Vec<ParamAssignmentKind> = tok(TokenType::LeftParen) _ params:param_assignment() ** (_ tok(TokenType::Comma) _) _ tok(TokenType::RightParen) { params }
    rule ref_to_var_init_decl() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ init:ref_spec_init() {
      names.into_iter().map(|name| {
        UntypedVarDecl {
          location: None,
          name,
          initializer: init.clone(),
        }
      }).collect()
    }
    // A reference or pointer type with its optional initial value, as a POU's
    // variable or a global variable declares it.
    rule ref_spec_init() -> InitialValueAssignmentKind = spec:ref_spec() _ initial_value:(tok(TokenType::Assignment) _ v:ref_initial_value() { v })? {
      InitialValueAssignmentKind::Reference(ReferenceInitializer { initial_value, ..spec })
    }
    // A reference or pointer type with no initial value, as an external
    // declaration names it.
    rule ref_spec() -> ReferenceInitializer = syntax:ref_to_keyword() _ target:ref_to_target() {
      ReferenceInitializer { target, initial_value: None, syntax }
    }
    // Matches the IEC `REF_TO` keyword or one of the TwinCAT/CODESYS
    // `REFERENCE TO` / `POINTER TO` keyword pairs, returning which surface
    // syntax matched. See `specs/design/reference-to-twincat.md` and
    // `specs/design/adr-and-pointer-to.md`.
    rule ref_to_keyword() -> RefSyntax =
      tok(TokenType::RefTo) { RefSyntax::RefTo }
      / reference_return_keyword()
    // The TwinCAT/CODESYS keyword pairs, `REFERENCE TO` and `POINTER TO`:
    // all of `ref_to_keyword()` but the IEC `REF_TO`, and all that may spell
    // a reference return type in place.
    rule reference_return_keyword() -> RefSyntax =
      tok(TokenType::Reference) _ tok(TokenType::To) { RefSyntax::ReferenceTo }
      / tok(TokenType::Pointer) _ tok(TokenType::To) { RefSyntax::PointerTo }
    // Matches the TwinCAT/CODESYS `REF=` binding operator, returning the `=`
    // token (used for the assignment span). The `=` must immediately follow
    // `REF` with no intervening whitespace (no `_`), so `REF =` is not a binding
    // operator. `REF` may be the `Ref` keyword token (when `--allow-ref-to`/
    // Edition 3 is also active) or a demoted identifier `REF` (when only
    // `--allow-reference-to` is set). Matching is case-insensitive to stay
    // consistent with the rest of the lexer: the `Ref` keyword is itself lexed
    // case-insensitively, so `ref=` behaves the same as `REF=`, exactly as IEC
    // 61131-3 (a case-insensitive language) treats every other keyword.
    rule ref_bind_op() -> &'input Token =
      tok(TokenType::Ref) eq:tok(TokenType::Equal) { eq }
      / contextual_keyword("REF") eq:tok(TokenType::Equal) { eq }
    // Matches the TwinCAT/CODESYS `S=` (set) and `R=` (reset) assignment
    // operators, same technique as `ref_bind_op()`: the letter and `=` must
    // be adjacent (no `_`), so `S = x` is not the operator. `S`/`R` are
    // always plain identifiers here (unlike `REF`, there is no keyword
    // token for them) -- deliberately not a demoted keyword, since `S` and
    // `R` are common variable names and this would demote every occurrence.
    rule set_bind_op() -> &'input Token =
      contextual_keyword("S") eq:tok(TokenType::Equal) { eq }
    rule reset_bind_op() -> &'input Token =
      contextual_keyword("R") eq:tok(TokenType::Equal) { eq }
    rule ref_initial_value() -> ReferenceInitialValue =
      t:tok(TokenType::Null) { ReferenceInitialValue::Null(t.span.clone()) }
      / tok(TokenType::Ref) _ tok(TokenType::LeftParen) _ v:variable() _ tok(TokenType::RightParen) { ReferenceInitialValue::Ref(v) }
    rule ref_to_target() -> ReferenceTarget =
      subranges:array_subranges() { ReferenceTarget::Array(subranges) }
      // A reference type spelled in place: `REF_TO REF_TO INT`, and the
      // TwinCAT/CODESYS `POINTER TO POINTER TO INT`, at any depth.
      / syntax:ref_to_keyword() _ target:ref_to_target() { ReferenceTarget::Reference(Box::new(ReferenceSpec { syntax, target })) }
      / tn:non_generic_type_name() { ReferenceTarget::Named(tn) }
    pub rule output_declarations() -> Vec<VarDecl> = tok(TokenType::VarOutput) _ qualifier:retention_qualifier()? _ declarations:semisep_or_empty(<var_init_decl()>) _ tok(TokenType::EndVar) {
      VarDeclarations::flat_map(declarations, VariableType::Output, qualifier)
    }
    // `VAR_IN_OUT CONSTANT` (TwinCAT/CODESYS) is parsed unconditionally;
    // `--allow-in-out-constant` gates it after parsing (ADR-0040).
    pub rule input_output_declarations() -> Vec<VarDecl> = tok(TokenType::VarInOut) _ qualifier:(tok(TokenType::Constant) { DeclarationQualifier::Constant })? _ declarations:semisep_or_empty(<var_declaration()>) _ tok(TokenType::EndVar) {
      VarDeclarations::flat_map(declarations, VariableType::InOut, qualifier)
    }
    rule var_declaration() -> Vec<UntypedVarDecl> = temp_var_decl()
    rule temp_var_decl() -> Vec<UntypedVarDecl> = string_var_declaration() / var1_declaration() / array_var_declaration() / structured_var_declaration()
    rule var1_declaration() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ init:(spec:subrange_specification__with_range() {InitialValueAssignmentKind::Subrange(SubrangeInitialValueAssignment::bare(spec))} / values:enumerated_specification__only_values()  {InitialValueAssignmentKind::EnumeratedValues(EnumeratedValuesInitializer{ values, initial_value: None})} / spec:simple_specification() { InitialValueAssignmentKind::LateResolvedType(LateResolvedInitializer::bare(spec))} ) {
      // TODO this could eventually cause duplicated definitions because
      // multiple variables have the same type declaration
      names.iter().map(|identifier| {
        UntypedVarDecl {
          location: None,
          name: identifier.clone(),
          initializer: init.clone(),
        }
      }).collect()
    }
    rule array_var_declaration() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ spec:array_specification() {
      names.iter().map(|identifier| {
        let init = ArrayInitialValueAssignment { spec: spec.clone(), initial_values: vec![] };
        UntypedVarDecl {
          location: None,
          name: identifier.clone(),
          initializer: InitialValueAssignmentKind::Array(init),
        }
      }).collect()
    }
    rule structured_var_declaration() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ name:structure_type_name() {
      names.iter().map(|identifier| {
        let init = StructureInitializationDeclaration { type_name: name.clone(), elements_init: vec![] };
        UntypedVarDecl {
          location: None,
          name: identifier.clone(),
          initializer: InitialValueAssignmentKind::Structure(init),

        }
      }).collect()
    }
    rule var_declarations() -> VarDeclarations = tok(TokenType::Var) _ qualifier:(tok(TokenType::Constant) {DeclarationQualifier::Constant})? _ declarations:semisep_or_empty(<var_init_decl()>) _ tok(TokenType::EndVar) {
      VarDeclarations::Var(VarDeclarations::flat_map(declarations, VariableType::Var, qualifier))
    }
    rule retentive_var_declarations() -> VarDeclarations = tok(TokenType::Var) _ tok(TokenType::Retain) _ declarations:semisep_or_empty(<var_init_decl()>) _ tok(TokenType::EndVar) {
      let qualifier = Option::Some(DeclarationQualifier::Retain);
      VarDeclarations::Var(VarDeclarations::flat_map(declarations, VariableType::Var, qualifier))
    }
    rule persistent_var_declarations() -> VarDeclarations = tok(TokenType::Var) _ qualifier:persistent_qualifier() _ declarations:semisep_or_empty(<var_init_decl()>) _ tok(TokenType::EndVar) {
      VarDeclarations::Var(VarDeclarations::flat_map(declarations, VariableType::Var, Some(qualifier)))
    }
    // The storage qualifier of a variable block: IEC 61131-3 `RETAIN` and
    // `NON_RETAIN`, or one of the `PERSISTENT` forms.
    rule retention_qualifier() -> DeclarationQualifier = persistent_qualifier() / tok(TokenType::Retain) { DeclarationQualifier::Retain } / tok(TokenType::NonRetain) { DeclarationQualifier::NonRetain }
    // `--allow-persistent-var` extension, not part of IEC 61131-3:
    // `PERSISTENT`, or `PERSISTENT` combined with `RETAIN` in either order
    // (CODESYS and TwinCAT accept both orders and give them one meaning).
    // With the flag off, `PERSISTENT` is demoted to an identifier, so none
    // of these alternatives can match.
    rule persistent_qualifier() -> DeclarationQualifier =
      tok(TokenType::Retain) _ tok(TokenType::Persistent) { DeclarationQualifier::RetainPersistent }
      / tok(TokenType::Persistent) _ tok(TokenType::Retain) { DeclarationQualifier::RetainPersistent }
      / tok(TokenType::Persistent) { DeclarationQualifier::Persistent }
    rule located_var_declarations() -> VarDeclarations = tok(TokenType::Var) _ qualifier:(tok(TokenType::Constant) { DeclarationQualifier::Constant } / tok(TokenType::Retain) {DeclarationQualifier::Retain} / tok(TokenType::NonRetain) {DeclarationQualifier::NonRetain})? _ declarations:semisep_or_empty(<located_var_decl()>) _ tok(TokenType::EndVar) {
      let qualifier = qualifier.unwrap_or(DeclarationQualifier::Unspecified);
      VarDeclarations::Located(VarDeclarations::map(declarations, &qualifier))
    }
    rule located_var_decl() -> VarDecl = name:variable_name()? _ location:location() _ tok(TokenType::Colon) _ initializer:located_var_spec_init() {
      VarDecl {
        identifier: VariableIdentifier::new_direct(name, location),
        // TODO Is the type always var?
        var_type: VariableType::Var,
        qualifier: DeclarationQualifier::Unspecified,
        initializer,
        block: next_block_id(),
        type_id: None,
        reset_on_call: false,
        edge: None,
      }
    }
    // We use the same type as in other places for VarInit, but the external always omits the initializer
    rule external_var_declarations() -> VarDeclarations = tok(TokenType::VarExternal) _ qualifier:(tok(TokenType::Constant) {DeclarationQualifier::Constant})? _ declarations:semisep_or_empty(<external_declaration()>) _ tok(TokenType::EndVar) {
      let qualifier = qualifier.unwrap_or(DeclarationQualifier::Unspecified);
      VarDeclarations::External(VarDeclarations::map(declarations, &qualifier))
    }
    // TODO external_declaration_spec needs structure_type_name and others
    rule external_declaration_spec() -> InitialValueAssignmentKind = spec:ref_spec() {
      InitialValueAssignmentKind::Reference(spec)
    } / spec:subrange_specification__with_range() {
      InitialValueAssignmentKind::Subrange(SubrangeInitialValueAssignment::bare(spec))
    } / spec:array_specification() {
      InitialValueAssignmentKind::Array(ArrayInitialValueAssignment {
        spec,
        initial_values: vec![],
      })
    } / width:(t:tok(TokenType::String) { (StringType::String, t) } / t:tok(TokenType::WString) { (StringType::WString, t) }) _ length:string_length_spec()? {
      // Before simple_specification, which stops at the `[` of `STRING[10]`.
      InitialValueAssignmentKind::String(StringInitializer {
        length,
        width: width.0,
        initial_value: None,
        keyword_span: width.1.span.clone(),
      })
    } / type_name:simple_specification() {
      InitialValueAssignmentKind::Simple(SimpleInitializer {
        type_name,
        initial_value: None,
      })
    }
    rule external_declaration() -> VarDecl = name:global_var_name() _ tok(TokenType::Colon) _ spec:external_declaration_spec() {
      VarDecl {
        identifier: VariableIdentifier::Symbol(name),
        var_type: VariableType::External,
        qualifier: DeclarationQualifier::Unspecified,
        initializer: spec,
        block: next_block_id(),
        type_id: None,
        reset_on_call: false,
        edge: None,
      }
    }
    rule global_var_name() -> Id = i:identifier() { i }
    rule global_var_declarations__qualifier() -> DeclarationQualifier = tok(TokenType::Constant) { DeclarationQualifier::Constant } / persistent_qualifier() / tok(TokenType::Retain) { DeclarationQualifier::Retain }
    pub rule global_var_declarations() -> Vec<VarDecl> = tok(TokenType::VarGlobal) _ qualifier:global_var_declarations__qualifier()? _ declarations:semisep_or_empty(<global_var_decl()>) _ tok(TokenType::EndVar) {
      // TODO set the options - this is pretty similar to VarInit - maybe it should be the same
      let declarations = declarations.into_iter().flatten();
      declarations.into_iter().map(|declaration| {
        let qualifier = qualifier.clone().unwrap_or(DeclarationQualifier::Unspecified);
        let mut declaration = declaration;
        declaration.qualifier = qualifier;
        declaration
      }).collect()
    }
    // IEC 61131-3 Ed. 2, B.1.4.3 spells this as one rule,
    //   global_var_decl ::= global_var_spec ':' [ located_var_spec_init | function_block_type_name ]
    //   global_var_spec ::= global_var_list | [global_var_name] location
    // but a PEG choice inside global_var_spec cannot backtrack once
    // global_var_list has consumed the name of `name AT %IX0.0 : BOOL`. So the
    // located form is its own alternative, tried first. It is exactly the
    // located_var_decl of a VAR block, declared as a global.
    rule global_var_decl() -> (Vec<VarDecl>) = d:located_var_decl() {
      vec![VarDecl { var_type: VariableType::Global, ..d }]
    } / symbolic_global_var_decl()
    rule symbolic_global_var_decl() -> (Vec<VarDecl>) = names:global_var_list() _ tok:tok(TokenType::Colon) _ initializer:(l:located_var_spec_init() { l } / f:function_block_type_name() { InitialValueAssignmentKind::FunctionBlock(FunctionBlockInitialValueAssignment{type_name: f, init: vec![] })})? {
      names.into_iter().map(|name| {
        let init = initializer.clone().unwrap_or(InitialValueAssignmentKind::None(SourceSpan::join(&tok.span, &tok.span)));
        VarDecl {
          identifier: VariableIdentifier::Symbol(name),
          var_type: VariableType::Global,
          qualifier: DeclarationQualifier::Unspecified,
          // TODO this is clearly wrong
          initializer: init,
          block: next_block_id(),
          type_id: None,
          reset_on_call: false,
          edge: None,
        }
      }).collect()
     }
    // TODO this is completely fabricated - it isn't correct.
    // The string and structure alternatives come before simple_spec_init: it
    // succeeds on a bare `STRING` or type name without consuming the `:=` or
    // `[n]` that follows, which commits the choice and fails the declaration.
    rule located_var_spec_init() -> InitialValueAssignmentKind = ref_spec_init() / subrange_spec_init__inline() / arr:array_spec_init() { InitialValueAssignmentKind::Array(arr) } / string_spec__with_expression() / s:single_byte_string_spec() { InitialValueAssignmentKind::String(s) } / s:double_byte_string_spec() { InitialValueAssignmentKind::String(s) } / init:initialized_structure__without_ambiguous() { late_resolved_members(init) } / located_var_spec_init__simple()
    // A type name with no value: an elementary type is a keyword, so the
    // declaration is simple; any other name is recorded for the type
    // resolver to classify, or to report as undeclared (ADR-0050), as for
    // a variable declared in a POU.
    rule located_var_spec_init__simple() -> InitialValueAssignmentKind = !(simple_specification() _ tok(TokenType::Assignment)) i:type_name() {
      InitialValueAssignmentKind::LateResolvedType(LateResolvedInitializer::bare(i))
    } / simple:simple_spec_init() { simple }
    rule location() -> AddressAssignment = tok(TokenType::At) _ v:direct_variable() { v }
    rule global_var_list() -> Vec<Id> = names:global_var_name() ++ (_ tok(TokenType::Comma) _) { names }
    rule string_var_declaration() -> Vec<UntypedVarDecl> = string_var_declaration__with_expression() / single_byte_string_var_declaration() / double_byte_string_var_declaration()
    rule string_var_declaration__with_expression() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ init:string_spec__with_expression() {
      names.into_iter().map(|name| {
        UntypedVarDecl {
          location: None,
          name,
          initializer: init.clone(),
        }
      }).collect()
    }
    // A string initializer written as an expression, a constant's name in
    // practice (`s : STRING[20] := DEFAULT_NAME;`), recorded as StringExpr
    // for xform_fold_initializer_expressions to fold to a literal or to
    // diagnose. Only a value that is not a literal is taken: a literal is
    // the standard String shape of the alternatives after this one, and a
    // literal of the wrong kind (`STRING := 5`) stays the syntax error it
    // was rather than becoming a semantic error here.
    //
    // This comes before the literal alternatives because they succeed on a
    // bare `STRING` without consuming the `:=` that follows, which commits
    // the choice and leaves the `:=` to fail the declaration.
    rule string_spec__with_expression() -> InitialValueAssignmentKind = width:(t:tok(TokenType::String) { (StringType::String, t) } / t:tok(TokenType::WString) { (StringType::WString, t) }) _ length:string_length_spec()? _ tok(TokenType::Assignment) _ e:expression() {?
      if literal_value_of(&e).is_some() {
        Err("a literal is a string initializer")
      } else {
        Ok(InitialValueAssignmentKind::StringExpr(StringExprInitializer {
          length,
          width: width.0,
          initial_value: e,
          keyword_span: width.1.span.clone(),
        }))
      }
    }
    rule single_byte_string_var_declaration() -> Vec<UntypedVarDecl> = names:var1_list() _ tok(TokenType::Colon) _ spec:single_byte_string_spec() {
      names.into_iter().map(|name| {
        let span = name.span.clone();
        UntypedVarDecl {
          location: None,
          name,
          initializer: InitialValueAssignmentKind::String(spec.clone()),
        }
      }).collect()
    }
    rule single_byte_string_spec() -> StringInitializer = start:tok(TokenType::String) _ length:string_length_spec()? _ initial_value:(tok(TokenType::Assignment) _ v:single_byte_character_string() {v})? {
      StringInitializer {
        length,
        width: StringType::String,
        initial_value,
        keyword_span: start.span.clone(),
      }
    }
    rule double_byte_string_var_declaration() -> Vec<UntypedVarDecl> =  names:var1_list() _ tok(TokenType::Colon) _ spec:double_byte_string_spec() {
      names.into_iter().map(|name| {
        UntypedVarDecl {
          location: None,
          name,
          initializer: InitialValueAssignmentKind::String(spec.clone()),
        }
      }).collect()
    }
    rule double_byte_string_spec() -> StringInitializer = start:tok(TokenType::WString) _ length:string_length_spec()? _ initial_value:(tok(TokenType::Assignment) _ v:double_byte_character_string() {v})? {
      StringInitializer {
        length,
        width: StringType::WString,
        initial_value,
        keyword_span: start.span.clone(),
      }
    }
    // CODESYS/TwinCAT accept STRING(n)/WSTRING(n) with parentheses as an
    // alternate delimiter to the standard STRING[n]/WSTRING[n] brackets.
    // The parenthesis form is an extension (not standard IEC
    // 61131-3), so the grammar accepts it permissively here and
    // rule_token_no_paren_string_length rejects it (P4042) unless
    // allow_paren_string_length is set.
    rule string_length_spec() -> IntegerRef =
      tok(TokenType::LeftBracket) _ i:string_length(TokenType::RightBracket) _ tok(TokenType::RightBracket) { i }
      / tok(TokenType::LeftParen) _ i:string_length(TokenType::RightParen) _ tok(TokenType::RightParen) { i }
    // A length may also be a constant expression (`N * 2`), an extension that
    // xform_resolve_constant_expressions evaluates and gates. A length that is
    // a whole literal or name keeps its plain form, so the expression is
    // tried only when the plain length is not followed by `end`.
    rule string_length(end: TokenType) -> IntegerRef
      = i:integer_ref() &(_ tok(end.clone())) { i }
      / e:expression() { IntegerRef::Expression(Box::new(e)) }
    rule incompl_located_var_declarations() -> VarDeclarations = tok(TokenType::Var) _ qualifier:(tok(TokenType::Retain) {DeclarationQualifier::Retain} / tok(TokenType::NonRetain) {DeclarationQualifier::NonRetain})? _ declarations:semisep_or_empty(<incompl_located_var_decl()>) _ tok(TokenType::EndVar) {
      let declarations = declarations.into_iter().map(|decl| {
        let qualifier = qualifier
          .clone()
          .unwrap_or(DeclarationQualifier::Unspecified);

        IncomplVarDecl {
          name: decl.name,
          qualifier,
          loc: decl.loc,
          spec: decl.spec,
        }
      }).collect();
      VarDeclarations::Incomplete(declarations)
    }
    rule incompl_located_var_decl() -> IncomplVarDecl = name:variable_name() _ loc:incompl_location() _ tok(TokenType::Colon) _ spec:var_spec() {
      IncomplVarDecl {
        name,
        qualifier: DeclarationQualifier::Unspecified,
        loc,
        spec,
      }
    }
    rule incompl_location() -> AddressAssignment = tok(TokenType::At) _ t:tok(TokenType::DirectAddressIncomplete) {?
      AddressAssignment::try_from(t.text.as_str()).map(|address| address.with_position(t.span.clone()))
    }
    rule var_spec() -> VariableSpecificationKind =
      sr:subrange_specification__with_range() { VariableSpecificationKind::Subrange(sr) }
      / e:enumerated_specification() { VariableSpecificationKind::Enumerated(e) }
      / a:array_specification() { VariableSpecificationKind::Array(a) }
      / tok:tok(TokenType::String) length:(_ l:string_length_spec() { l })? { VariableSpecificationKind::String(StringSpecification{ width: StringType::String, length, keyword_span: tok.span.clone(), }) }
      / tok:tok(TokenType::WString) length:(_ l:string_length_spec() { l })? { VariableSpecificationKind::String(StringSpecification{ width: StringType::WString, length, keyword_span: tok.span.clone(), }) }
      / et:elementary_type_name() { VariableSpecificationKind::Simple(et) }
      / id:type_name() { VariableSpecificationKind::Ambiguous(id) }

    // B.1.5.1 Functions
    rule function_name() -> Id = standard_function_name() / derived_function_name() / t:tok(TokenType::Mod) { Id::from(t.text.as_str()).with_position(t.span.clone()) } / t:tok(TokenType::And) { Id::from(t.text.as_str()).with_position(t.span.clone()) } / t:tok(TokenType::Or) { Id::from(t.text.as_str()).with_position(t.span.clone()) } / t:tok(TokenType::Xor) { Id::from(t.text.as_str()).with_position(t.span.clone()) } / t:tok(TokenType::Not) { Id::from(t.text.as_str()).with_position(t.span.clone()) }
    rule standard_function_name() -> Id = identifier()
    rule derived_function_name() -> Id = identifier()
    rule function_return_type() -> FunctionReturnType =
      tok:tok(TokenType::String) length:(_ l:string_length_spec() { l })? { FunctionReturnType::String(StringSpecification{ width: StringType::String, length, keyword_span: tok.span.clone(), }) }
      / tok:tok(TokenType::WString) length:(_ l:string_length_spec() { l })? { FunctionReturnType::WString(StringSpecification{ width: StringType::WString, length, keyword_span: tok.span.clone(), }) }
      // A subrange spelled in place (`UINT(0..100)`), an extension that
      // rule_subrange_return_type_allowed gates. It is the rule a variable
      // declaration's subrange uses, so a bound means the same in both. It
      // is tried ahead of the elementary type name because an integer type
      // keyword followed by `(` can only start a subrange.
      / start:position!() sr:subrange_specification__with_range() end:position!() { FunctionReturnType::Subrange(SubrangeReturnType::new(sr, span_of_tokens(tokens, start, end))) }
      // A TwinCAT/CODESYS reference or pointer spelled in place
      // (`METHOD M : REFERENCE TO ST_R`). The keywords are demoted unless
      // their flag is on, so the flag gates this as it gates a variable
      // declared the same way. `REF_TO` is not accepted here: IEC 61131-3
      // reaches a reference result only through a named type.
      / start:position!() syntax:reference_return_keyword() _ target:ref_to_target() end:position!() { FunctionReturnType::Reference(ReferenceReturnType::new(ReferenceSpec { syntax, target }, span_of_tokens(tokens, start, end))) }
      / et:elementary_type_name() { FunctionReturnType::Named(et) }
      / dt:derived_type_name() { FunctionReturnType::Named(dt) }
    rule function_declaration() -> FunctionDeclaration = tok(TokenType::Function) _  name:derived_function_name() rt:(_ tok(TokenType::Colon) _ rt:function_return_type() {rt})? _ pou_header_semicolon()? _ var_decls:(io:io_var_declarations() / func:function_var_decls() { vec![ func ] } / temp:temp_var_decls() { vec![ temp ] } / stat:stat_var_decls() { vec![ stat ] }) ** _ _ body:function_body() _ tok(TokenType::EndFunction) {
      let var_decls = VarDeclarations::flatten(var_decls);
      let (variables, _) = VarDeclarations::drain_var_decl(var_decls);
      FunctionDeclaration {
        name,
        return_type: rt,
        variables,
        body,
        result: Default::default(),
      }
    }
    rule io_var_declarations() -> Vec<VarDeclarations> = input_declarations() / o:output_declarations() { vec![VarDeclarations::Outputs(o)] } / io:input_output_declarations() { vec![VarDeclarations::Inouts(io)] }
    rule function_var_decls() -> VarDeclarations = tok(TokenType::Var) _ qualifier:(tok(TokenType::Constant) {DeclarationQualifier::Constant})? _ vars:semisep_or_empty(<var2_init_decl()>) _ tok(TokenType::EndVar) {
      VarDeclarations::Var(VarDeclarations::flat_map(vars, VariableType::Var, qualifier))
    }
    // TODO add instruction_list
    rule function_body() -> Vec<StmtKind> = statement_list()
    rule var2_init_decl() -> Vec<UntypedVarDecl> = structured_var_init_decl__without_ambiguous() / array_var_init_decl() / ref_to_var_init_decl() / string_var_declaration() / var1_init_decl__with_ambiguous_struct()

    // B.1.5.2 Function blocks
    // IEC 61131 defines separate standard and derived function block names,
    // but we don't need that distinction here.
    rule function_block_type_name() -> TypeName = type_name()
    rule derived_function_block_name() -> TypeName = declared_type_name()
    // OOP extension: comma-separated list of type names,
    // e.g. `IMPLEMENTS I_Hydraulics, I_Brake`. Only produced when EXTENDS
    // or IMPLEMENTS tokens are recognized (allow_fb_inheritance), since
    // both are demoted to identifiers otherwise.
    rule type_name_list() -> Vec<TypeName> = names:type_name() ++ (_ tok(TokenType::Comma) _) { names }

    // OOP extension: METHOD ... END_METHOD, declared on a function block.
    // TwinCAT's `.TcPOU` XML form stores each method as a separate `<Method>`
    // element; `ironplc-sources` reconstructs the textual form from that
    // element and inserts it before the function block body, so the XML form
    // reaches `MethodDeclaration` through this rule as well. See ADR-0041
    // Phase 1.
    // A qualifier between `METHOD`/`FUNCTION_BLOCK` and the name. Except
    // for `ABSTRACT`, the words are contextual keywords, so they stay
    // ordinary identifiers everywhere else.
    rule member_qualifier() -> MemberQualifier =
      t:tok(TokenType::Abstract) { MemberQualifier { kind: MemberQualifierKind::Abstract, span: t.span.clone() } }
      / t:contextual_keyword("PUBLIC") { MemberQualifier { kind: MemberQualifierKind::Access(AccessSpecifier::Public), span: t.span.clone() } }
      / t:contextual_keyword("PRIVATE") { MemberQualifier { kind: MemberQualifierKind::Access(AccessSpecifier::Private), span: t.span.clone() } }
      / t:contextual_keyword("PROTECTED") { MemberQualifier { kind: MemberQualifierKind::Access(AccessSpecifier::Protected), span: t.span.clone() } }
      / t:contextual_keyword("INTERNAL") { MemberQualifier { kind: MemberQualifierKind::Access(AccessSpecifier::Internal), span: t.span.clone() } }
      / t:contextual_keyword("FINAL") { MemberQualifier { kind: MemberQualifierKind::Final, span: t.span.clone() } }
      / t:contextual_keyword("OVERRIDE") { MemberQualifier { kind: MemberQualifierKind::Override, span: t.span.clone() } }
    // Qualifiers in source order; their order and combination are checked
    // after parsing. A word is only a qualifier when the declaration's name
    // still follows it, so `METHOD Override : BOOL` is a method named
    // `Override`. The name must not be the start of a statement either:
    // in `METHOD Override x := 1;` the method has no header and `x := 1;`
    // is its body.
    rule member_qualifiers() -> MemberQualifiers = qs:(q:member_qualifier() &(_ (member_qualifier() / identifier() !(_ statement_continuation()))) { q }) ** _ {
      MemberQualifiers::new(qs)
    }
    // The token after the first identifier of a statement: `x := `,
    // `x(`, `x.`, `x[`, `x^`, or `x REF=`/`x S=`/`x R=`.
    rule statement_continuation() =
      tok(TokenType::Assignment) / tok(TokenType::LeftParen) / tok(TokenType::Period)
      / tok(TokenType::LeftBracket) / tok(TokenType::Caret)
      / ref_bind_op() / set_bind_op() / reset_bind_op()

    // `method_header` is `METHOD qualifiers name (: return_type)?`, shared
    // with an interface's method prototype. It returns the `METHOD` token
    // for the span.
    rule method_header() -> (&'input Token, MemberQualifiers, Id, Option<FunctionReturnType>) = start:tok(TokenType::Method) _ qualifiers:member_qualifiers() _ name:identifier() rt:(_ tok(TokenType::Colon) _ rt:function_return_type() {rt})? {
      (start, qualifiers, name, rt)
    }

    // Unlike a function, a method may have an empty body: an `ABSTRACT`
    // method has none, and TwinCAT writes a do-nothing method that way.
    rule method_declaration() -> MethodDeclaration = header:method_header() _ pou_header_semicolon()? _ decls:(io:io_var_declarations() { io } / other:other_var_declarations() { vec![other] } / temp:temp_var_decls() { vec![temp] } / inst:inst_var_decls() { vec![inst] } / stat:stat_var_decls() { vec![stat] }) ** _ _ body:function_body()? _ end:tok(TokenType::EndMethod) {
      let decls = VarDeclarations::flatten(decls);
      let (variables, _) = VarDeclarations::drain_var_decl(decls);
      let (start, qualifiers, name, return_type) = header;
      MethodDeclaration {
        qualifiers,
        accessor: None,
        name,
        return_type,
        implicit_variables: vec![],
        variables,
        body: body.unwrap_or_default(),
        span: SourceSpan::join(&start.span, &end.span),
        result: Default::default(),
      }
    }

    // OOP extension: PROPERTY name : type, with an optional GET and an
    // optional SET accessor, then END_PROPERTY. `GET`/`SET` are matched by
    // text because they stay identifiers everywhere else. TwinCAT's `.TcPOU`
    // form stores a `<Property>` element with `<Get>`/`<Set>` children;
    // `ironplc-sources` rebuilds this textual form from it. Each accessor
    // becomes a `MethodDeclaration`, see `PropertyDeclaration`.
    rule property_accessor_parts() -> (Vec<VarDecl>, Vec<StmtKind>) = decls:(io:io_var_declarations() { io } / other:other_var_declarations() { vec![other] } / temp:temp_var_decls() { vec![temp] }) ** _ _ body:function_body()? {
      let decls = VarDeclarations::flatten(decls);
      let (variables, _) = VarDeclarations::drain_var_decl(decls);
      (variables, body.unwrap_or_default())
    }
    // `property_header` is `PROPERTY name : type`, shared with an interface's
    // property prototype. It returns the `PROPERTY` token for the span.
    rule property_header() -> (&'input Token, Id, FunctionReturnType) = start:tok(TokenType::Property) _ nt:property_name_and_type() {
      (start, nt.0, nt.1)
    }
    rule property_name_and_type() -> (Id, FunctionReturnType) = name:identifier() _ tok(TokenType::Colon) _ property_type:function_return_type() {
      (name, property_type)
    }
    // A property declaration, unlike an interface's property prototype, may
    // carry member qualifiers: `PROPERTY PUBLIC Speed : INT`.
    rule property_declaration_header() -> (&'input Token, MemberQualifiers, Id, FunctionReturnType) = start:tok(TokenType::Property) _ qualifiers:member_qualifiers() _ nt:property_name_and_type() {
      (start, qualifiers, nt.0, nt.1)
    }
    rule property_declaration() -> PropertyDeclaration = header:property_declaration_header() _ get:(g:contextual_keyword("GET") _ parts:property_accessor_parts() _ e:tok(TokenType::EndGet) { (g, parts, e) })? _ set:(s:contextual_keyword("SET") _ parts:property_accessor_parts() _ e:tok(TokenType::EndSet) { (s, parts, e) })? _ end:tok(TokenType::EndProperty) {
      let (start, qualifiers, name, property_type) = header;
      let get = get.map(|(g, (variables, body), e)| {
        PropertyDeclaration::get_accessor(&name, &property_type, variables, body, SourceSpan::join(&g.span, &e.span))
      });
      let set = set.map(|(s, (variables, body), e)| {
        PropertyDeclaration::set_accessor(&name, &property_type, variables, body, SourceSpan::join(&s.span, &e.span))
      });
      PropertyDeclaration {
        qualifiers,
        name,
        property_type,
        get,
        set,
        span: SourceSpan::join(&start.span, &end.span),
      }
    }

    rule pou_member() -> PouMember = m:method_declaration() { PouMember::Method(Box::new(m)) } / p:property_declaration() { PouMember::Property(Box::new(p)) }

    // Methods and properties, in any order among themselves, come between
    // the variable blocks and the body: the order RuSTy and the Ed. 3
    // grammar use. A body before a member matches no target, so it is a
    // syntax error (ADR-0036). See "Position in the text form" in
    // specs/design/beckhoff-twincat-dialect.md.
    rule function_block_declaration() -> FunctionBlockDeclaration = start:tok(TokenType::FunctionBlock) _ qualifiers:member_qualifiers() _ name:derived_function_block_name() _ extends:(e:tok(TokenType::Extends) _ t:type_name() {(e, t)})? _ implements:(i:tok(TokenType::Implements) _ names:type_name_list() {(i, names)})? _ pou_header_semicolon()? _ decls:(io:io_var_declarations() { io } / other:other_var_declarations() { vec![other] } / temp:temp_var_decls() { vec![temp] } / stat:stat_var_decls() { vec![stat] }) ** _ _ members:(_ m:pou_member() {m}) ** _ _ body:function_block_body() _ end:tok(TokenType::EndFunctionBlock) {
      let (methods, properties) = split_members(members);

      let decls = VarDeclarations::flatten(decls);
      let (variables, _) = VarDeclarations::drain_var_decl(decls);

      let base = extends.as_ref().map(|(_, t)| t.clone());
      let implements_list = implements.as_ref().map(|(_, names)| names.clone()).unwrap_or_default();
      let oop = if !qualifiers.is_empty() || base.is_some() || !implements_list.is_empty() {
        let mut oop_spans: Vec<SourceSpan> = qualifiers.iter().map(|q| q.span.clone()).collect();
        if let Some((e, t)) = &extends {
          oop_spans.push(e.span.clone());
          oop_spans.push(t.span());
        }
        if let Some((i, names)) = &implements {
          oop_spans.push(i.span.clone());
          if let Some(last) = names.last() {
            oop_spans.push(last.span());
          }
        }
        let oop_span = oop_spans
          .into_iter()
          .reduce(|acc, span| SourceSpan::join(&acc, &span))
          .expect("at least one OOP token present");
        Some(FunctionBlockOop {
          base,
          implements: implements_list,
          qualifiers,
          span: oop_span,
        })
      } else {
        None
      };

      FunctionBlockDeclaration {
        name,
        variables,
        body,
        span: SourceSpan::join(&start.span, &end.span),
        oop,
        methods,
        properties,
      }
    }

    // OOP extension: a method signature inside an INTERFACE (Ed. 3 calls it
    // a method prototype). Only input, output and in-out blocks are
    // allowed, and there is no body.
    // A prototype has no body, so a `;` after its header cannot be the empty
    // statement that starts one: it is always the header's `;`, whatever
    // follows (`METHOD M : INT;` then `END_METHOD`, as TwinCAT writes an
    // interface's methods). `rule_token_no_pou_header_semicolon` enforces
    // `--allow-pou-header-semicolon` for it, as for a POU's header.
    rule method_prototype() -> MethodPrototype = header:method_header() (_ semicolon())? decls:(_ io:io_var_declarations() { io }) ** _ _ end:tok(TokenType::EndMethod) {
      let decls = VarDeclarations::flatten(decls);
      let (variables, _) = VarDeclarations::drain_var_decl(decls);
      let (start, qualifiers, name, return_type) = header;
      MethodPrototype {
        qualifiers,
        name,
        return_type,
        variables,
        span: SourceSpan::join(&start.span, &end.span),
      }
    }

    // OOP extension: a property signature inside an INTERFACE. Each
    // accessor that is present is an empty `GET END_GET` or `SET END_SET`.
    rule property_prototype() -> PropertyPrototype = header:property_header() get:(_ g:contextual_keyword("GET") _ e:tok(TokenType::EndGet) { SourceSpan::join(&g.span, &e.span) })? set:(_ s:contextual_keyword("SET") _ e:tok(TokenType::EndSet) { SourceSpan::join(&s.span, &e.span) })? _ end:tok(TokenType::EndProperty) {
      let (start, name, property_type) = header;
      PropertyPrototype {
        name,
        property_type,
        get,
        set,
        span: SourceSpan::join(&start.span, &end.span),
      }
    }

    rule interface_member() -> InterfaceMember = m:method_prototype() { InterfaceMember::Method(Box::new(m)) } / p:property_prototype() { InterfaceMember::Property(Box::new(p)) }

    // OOP extension: INTERFACE ... END_INTERFACE, with the method and
    // property prototypes it declares, in any order. TwinCAT's `.TcIO` form
    // stores each member as a `<Method>`/`<Property>` element;
    // `ironplc-sources` rebuilds this textual form from them.
    rule interface_declaration() -> InterfaceDeclaration = tok(TokenType::Interface) _ name:identifier() _ extends:(tok(TokenType::Extends) _ names:type_name_list() {names})? members:(_ m:interface_member() {m}) ** _ _ tok(TokenType::EndInterface) {
      let mut methods = Vec::new();
      let mut properties = Vec::new();
      for member in members {
        match member {
          InterfaceMember::Method(m) => methods.push(*m),
          InterfaceMember::Property(p) => properties.push(*p),
        }
      }
      InterfaceDeclaration {
        name,
        extends: extends.unwrap_or_default(),
        methods,
        properties,
      }
    }

    rule other_var_declarations() -> VarDeclarations = external_var_declarations() / var_declarations() / retentive_var_declarations() / non_retentive_var_declarations() / persistent_var_declarations() / incompl_located_var_declarations()
    rule temp_var_decls() -> VarDeclarations = tok(TokenType::VarTemp) _ declarations:semisep_or_empty(<var2_init_decl()>) _ tok(TokenType::EndVar) {
      VarDeclarations::Var(VarDeclarations::flat_map(declarations, VariableType::VarTemp, None))
    }
    // Only a method has this section, and it takes no qualifier.
    rule inst_var_decls() -> VarDeclarations = tok(TokenType::VarInst) _ declarations:semisep_or_empty(<var_init_decl()>) _ tok(TokenType::EndVar) {
      VarDeclarations::Var(VarDeclarations::flat_map(declarations, VariableType::VarInst, None))
    }
    // Only a function, a function block or a method has this section, and it
    // takes no qualifier and no direct address.
    rule stat_var_decls() -> VarDeclarations = tok(TokenType::VarStat) _ declarations:semisep_or_empty(<var2_init_decl()>) _ tok(TokenType::EndVar) {
      VarDeclarations::Var(VarDeclarations::flat_map(declarations, VariableType::VarStat, None))
    }
    rule non_retentive_var_declarations() -> VarDeclarations = tok(TokenType::Var) _ tok(TokenType::NonRetain) _ declarations:semisep_or_empty(<var_init_decl()>) _ tok(TokenType::EndVar) {
      let qualifier = Option::Some(DeclarationQualifier::NonRetain);
      VarDeclarations::Var(VarDeclarations::flat_map(declarations, VariableType::Var, qualifier))
    }
    // TODO add instruction_list
    rule function_block_body() -> FunctionBlockBodyKind = networks:sequential_function_chart() { FunctionBlockBodyKind::sfc(networks) } / statements:statement_list() { FunctionBlockBodyKind::stmts(statements) } / _ { FunctionBlockBodyKind::empty( )}

    // B.1.5.3 Program declaration
    rule program_type_name() -> Id = identifier()

    // A single declaration inside a program VAR block. Tries located first
    // (unambiguous due to the AT keyword) then falls back to non-located.
    rule program_var_decl() -> Vec<VarDecl> =
      l:located_var_decl() { vec![l] }
      / v:var_init_decl() { v.into_iter().map(|u| u.into_var_decl(VariableType::Var)).collect() }

    // A VAR block in a program that may contain both located and non-located
    // declarations (e.g. `Motor : FB; xStart AT %IX0.0 : BOOL;`).
    rule program_var_declarations() -> Vec<VarDeclarations> = tok(TokenType::Var) _ qualifier:(tok(TokenType::Constant) { DeclarationQualifier::Constant } / retention_qualifier())? _ declarations:semisep_or_empty(<program_var_decl()>) _ tok(TokenType::EndVar) {
      let qualifier = qualifier.unwrap_or(DeclarationQualifier::Unspecified);
      let mut located = Vec::new();
      let mut regular = Vec::new();
      for decl in declarations.into_iter().flatten() {
        let decl = decl.with_qualifier(qualifier.clone());
        match &decl.identifier {
          VariableIdentifier::Direct(_) => located.push(decl),
          VariableIdentifier::Symbol(_) => regular.push(decl),
        }
      }
      let mut result = Vec::new();
      if !regular.is_empty() {
        result.push(VarDeclarations::Var(regular));
      }
      if !located.is_empty() {
        result.push(VarDeclarations::Located(located));
      }
      result
    }

    // TODO program_access_decls
    //
    // Members take the place they take in a function block (see
    // `function_block_declaration`). IEC 61131-3 has no members in a
    // PROGRAM, so the grammar takes them unconditionally and
    // `rule_pou_member_allowed` in the analyzer enforces
    // `--allow-program-methods` (ADR-0040).
    pub rule program_declaration() -> ProgramDeclaration = tok(TokenType::Program) _ p:program_type_name() _ pou_header_semicolon()? _ decls:(access:program_access_decls() { vec![access] } / io:io_var_declarations() { io } / mixed:program_var_declarations() { mixed } / other:other_var_declarations() { vec![other] } / temp:temp_var_decls() { vec![temp] } / located:located_var_declarations() { vec![located] }) ** _ _ members:(_ m:pou_member() {m}) ** _ _ body:function_block_body() _ tok(TokenType::EndProgram) {
      let decls = VarDeclarations::flatten(decls);
      let (variables, remainder) = VarDeclarations::drain_var_decl(decls);
      let (access_variables, _) = VarDeclarations::drain_access(remainder);
      let (methods, properties) = split_members(members);
      ProgramDeclaration {
        name: p,
        variables,
        access_variables,
        body,
        methods,
        properties,
      }
    }
    // TODO
    rule program_access_decls() -> VarDeclarations = tok(TokenType::VarAccess) _ decls:semisep_oneplus(<program_access_decl()>) _ tok(TokenType::EndVar) {
      VarDeclarations::ProgramAccess(decls)
    }
    rule program_access_decl() -> ProgramAccessDecl = access_name:access_name() _ tok(TokenType::Colon) _ symbolic_variable:symbolic_variable() _ tok(TokenType::Colon) _ type_name:non_generic_type_name() _ direction:direction()? {
      ProgramAccessDecl {
        access_name,
        symbolic_variable,
        type_name,
        direction,
      }
    }

    // B.1.6 Sequential function chart elements
    pub rule sequential_function_chart() -> Vec<Network> = networks:sfc_network() ++ _ { networks }
    rule sfc_network() ->  Network = init:initial_step() _ elements:((s:step() {s} / a:action() {a} / t:transition() {t}) ** _) {
      Network {
        initial_step: init,
        elements
      }
    }
    rule initial_step() -> Step = tok(TokenType::InitialStep) _ step:step_body() { step }
    rule step() -> ElementKind = tok(TokenType::Step) _ step:step_body() { ElementKind::Step(step) }
    // The `name : associations END_STEP` tail shared by `INITIAL_STEP` and
    // `STEP`. One rule so the two cannot drift apart again (issue #1659):
    // each kept its own copy, and neither accepted every legal body. The
    // association list may be empty, and every association ends in `;`.
    rule step_body() -> Step = name:step_name() _ tok(TokenType::Colon) _ action_associations:semisep_or_empty(<action_association()>) _ tok(TokenType::EndStep) {
      Step {
        name,
        action_associations,
      }
    }
    rule step_name() -> Id = identifier()
    rule action_association() -> ActionAssociation = name:action_name() _ tok(TokenType::LeftParen) _ qualifier:action_qualifier()? _ indicators:(tok(TokenType::Comma) _ i:indicator_name() ** (_ tok(TokenType::Comma) _) { i })? _ tok(TokenType::RightParen) {
      ActionAssociation {
        name,
        qualifier,
        indicators: indicators.unwrap_or_default(),
      }
    }
    rule action_name() -> Id = identifier()
    rule action_qualifier() -> ActionQualifier =
      id_eq("N") { ActionQualifier::N }
      / id_eq("R") { ActionQualifier::R }
      / id_eq("S") { ActionQualifier::S }
      / id_eq("L") { ActionQualifier::L }
      / id_eq("D") { ActionQualifier::D }
      / id_eq("P") { ActionQualifier::P }
      / id_eq("SD") _ tok(TokenType::Comma) _ at:action_time() { ActionQualifier::SD(at) }
      / id_eq("DS") _ tok(TokenType::Comma) _ at:action_time() { ActionQualifier::DS(at) }
      / id_eq("SL") _ tok(TokenType::Comma) _ at:action_time() { ActionQualifier::SL(at) }
      / id_eq("P1") _ tok(TokenType::Comma) _ at:action_time() { ActionQualifier::PR(at) }
      / id_eq("P0") _ tok(TokenType::Comma) _ at:action_time() { ActionQualifier::PF(at) }
    rule timed_qualifier() -> TimedQualifier =
      id_eq("L") { TimedQualifier::L }
      / id_eq("D") { TimedQualifier::D }
      / id_eq("SD") { TimedQualifier::SD }
      / id_eq("DS") { TimedQualifier::DS }
      / id_eq("SL") { TimedQualifier::SL }
    rule action_time() -> ActionTimeKind = dur:duration() { ActionTimeKind::Duration(dur) } / var:variable_name() { ActionTimeKind::VariableName(var)}
    rule indicator_name() -> Id = variable_name()
    rule transition() -> ElementKind = tok(TokenType::Transition) _ name:transition_name()? _ priority:(tok(TokenType::LeftParen) _ id_eq("PRIORITY") _ tok(TokenType::Assignment) _ p:integer() _ tok(TokenType::RightParen) {p})? _ tok(TokenType::From) _ from:steps() _ tok(TokenType::To) _ to:steps() _ condition:transition_condition() _ tok(TokenType::EndTransition) {?
      let mut prio : Option<u32> = None;
      if let Some(p) = priority {
          let p = p.value.try_into().map_err(|e| "priority")?;
          prio = Some(p);
      }
      Ok(ElementKind::Transition(Transition {
        name,
        priority: prio,
        from,
        to,
        condition,
      }))
    }
    rule transition_name() -> Id = identifier()
    rule steps() -> Vec<Id> = name:step_name() {
      vec![name]
    } / tok(TokenType::LeftParen) _ n1:step_name() _ tok(TokenType::Comma) _ n2:step_name() _ nr:(tok(TokenType::Comma) _ n:step_name()) ** _ _ tok(TokenType::RightParen) {
      // TODO need to extend with nr
      vec![n1, n2]
    }
    // TODO add simple_instruction_list , fbd_network, rung
    rule transition_condition() -> Expr =  tok(TokenType::Assignment) _ expr:expression() _ tok(TokenType::Semicolon) { expr }
    rule action() -> ElementKind = tok(TokenType::Action) _ name:action_name() _ tok(TokenType::Colon) _ body:function_block_body() _ tok(TokenType::EndAction) {
      ElementKind::Action(Action {
        name,
        body
      })
    }

    // B.1.7 Configuration elements
    rule configuration_name() -> Id = identifier()
    rule resource_type_name() -> Id = identifier()
    // TODO this is missing some
    pub rule configuration_declaration() -> ConfigurationDeclaration = tok(TokenType::Configuration) _ n:configuration_name() _ g:global_var_declarations()? _ r:resource_declaration() _ i:instance_specific_initializations()? _ tok(TokenType::EndConfiguration) {
      let g = g.unwrap_or_default();
      // TODO this should really be multiple items
      let r = vec![r];

      let mut fb_inits: Vec<FunctionBlockInit> = Vec::new();
      let mut located_var_inits: Vec<LocatedVarInit> = Vec::new();

      if let Some(inits) = i {
        for init in inits {
          match init {
              InstanceInitKind::FunctionBlockInit(fb_init) => fb_inits.push(*fb_init),
              InstanceInitKind::LocatedVarInit(located_var_init) => located_var_inits.push(*located_var_init),
          }
        }
      }

      ConfigurationDeclaration {
        name: n,
        global_var: g,
        resource_decl: r,
        fb_inits,
        located_var_inits,
      }
    }
    rule resource_declaration() -> ResourceDeclaration = tok(TokenType::Resource) _ n:resource_name() _ tok(TokenType::On) _ t:resource_type_name() _ g:global_var_declarations()? _ resource:single_resource_declaration() _ tok(TokenType::EndResource) {
      let g = g.unwrap_or_default();
      ResourceDeclaration {
        name: n,
        resource: t,
        global_vars: g,
        tasks: resource.0,
        programs: resource.1,
      }
    }
    // TODO need to have more than one
    rule single_resource_declaration() -> (Vec<TaskConfiguration>, Vec<ProgramConfiguration>) = t:semisep(<task_configuration()>)? _ p:semisep_oneplus(<program_configuration()>) { (t.unwrap_or_default(), p) }
    rule resource_name() -> Id = identifier()
    rule access_declarations() -> VarDeclarations = tok(TokenType::VarAccess) _ decls:semisep_oneplus(<access_declaration()>) _ tok(TokenType::EndVar) { VarDeclarations::ConfigAccess(decls) }
    rule access_declaration() -> AccessDeclaration = identifier:access_name() _ tok(TokenType::Colon) _ path:access_path() _ tok(TokenType::Colon) _ type_name:non_generic_type_name() _ direction:direction()? {
      AccessDeclaration {
        identifier,
        path,
        type_name,
        direction,
      }
    }
    rule access_path() -> AccessPathKind =
      resource_name:(r:resource_name() _ tok(TokenType::Period) _ { r })? var:direct_variable() {
        AccessPathKind::Direct(DirectAccessPath { resource_name, variable: var })
      }
      / resource_name:(r:resource_name() _ tok(TokenType::Period) _ { r })? program_name:(p:program_name() _ tok(TokenType::Period) _ { p })? fb_name:periodsep(<fb_name()>) _ variable:symbolic_variable() {
        AccessPathKind::Symbolic(SymbolicAccessPath { resource_name, program_name, fb_name, variable })
      }
    rule global_var_reference() -> GlobalVarReference =  resource_name:(r:resource_name() _ tok(TokenType::Period) _ { r })? name:global_var_name() s:(_ tok(TokenType::Period) _ s:structure_element_name() { s } )? {
      GlobalVarReference {
        resource_name,
        global_var_name: name,
        structure_element_name: s,
      }
    }
    rule access_name() -> Id = identifier()
    // TODO
    // rule program_output_reference() -> Blah = program_name() tok(TokenType::Period) symbolic_variable()
    rule program_name() -> Id = identifier()
    rule direction() -> Direction = tok(TokenType::ReadOnly) { Direction::ReadOnly } / tok(TokenType::ReadWrite) { Direction::ReadWrite }
    pub rule task_configuration() -> TaskConfiguration = tok(TokenType::Task) _ name:task_name() _ init:task_initialization() {
      TaskConfiguration {
        name,
        priority: init.0,
        interval: init.1,
        single: init.2,
      }
    }
    rule task_name() -> Id = identifier()
    pub rule task_initialization() -> (u32, Option<DurationLiteral>, Option<DataSourceKind>) = tok(TokenType::LeftParen) _ single:task_initialization_single()? _ interval:task_initialization_interval()? _ priority:task_initialization_priority() _ tok(TokenType::RightParen) { (priority, interval, single) }
    rule task_initialization_single() -> DataSourceKind = id_eq("SINGLE") _ tok(TokenType::Assignment) _ source:data_source_kind() _ tok(TokenType::Comma) { source }
    rule task_initialization_interval() -> DurationLiteral = id_eq("INTERVAL") _ tok(TokenType::Assignment) _ source:data_source_kind() _ tok(TokenType::Comma) {?
      match source {
        DataSourceKind::Constant(ConstantKind::Duration(duration)) => Ok(duration),
        _ => Err("duration literal for INTERVAL"),
      }
     }
    rule task_initialization_priority() -> u32 = id_eq("PRIORITY") _ tok(TokenType::Assignment) _ i:integer() {? i.value.try_into().map_err(|_e| "priority") }
    /// Parses a data source, which is either a constant or a global variable reference.
    /// See IEC 61131-3 production rule `data_source`.
    pub rule data_source_kind() -> DataSourceKind =
      constant:constant() { DataSourceKind::Constant(constant) }
      / gvr:global_var_reference() { DataSourceKind::GlobalVarReference(gvr) }
    // Keep for backward compatibility with existing callers
    pub rule data_source() -> ConstantKind = constant:constant() { constant }
    pub rule program_configuration() -> ProgramConfiguration = tok(TokenType::Program) _ storage:(tok(TokenType::Retain) {DeclarationQualifier::Retain} / tok(TokenType::NonRetain) {DeclarationQualifier::NonRetain})? _ name:program_name() task_name:( _ tok(TokenType::With) _ t:task_name() { t })? _ tok(TokenType::Colon) _ pt:program_type_name() elements:(_ tok(TokenType::LeftParen) _ e:prog_conf_elements() _ tok(TokenType::RightParen) { e })? {
      let mut sources: Vec<ProgramConnectionSource> = Vec::new();
      let mut sinks: Vec<ProgramConnectionSink> = Vec::new();
      let mut fb_tasks: Vec<FunctionBlockTask> = Vec::new();

      if let Some(elements) = elements {
        for elem in elements.into_iter() {
          match elem {
              ProgramConfigurationKind::Source(source) => { sources.push(source) },
              ProgramConfigurationKind::Sink(sink) => { sinks.push(sink) },
              ProgramConfigurationKind::FbTask(fb) => { fb_tasks.push(fb) },
          }
        }
      }

      ProgramConfiguration {
        name,
        storage,
        task_name,
        type_name: pt,
        fb_tasks,
        sources,
        sinks,
      }
     }
    rule prog_conf_elements() -> Vec<ProgramConfigurationKind> = commasep_oneplus(<prog_conf_element()>)
    rule prog_conf_element() -> ProgramConfigurationKind = fb:fb_task() { ProgramConfigurationKind::FbTask(fb) } / prog_cnxn()
    rule fb_task() -> FunctionBlockTask = fb_name:fb_name() _ tok(TokenType::With) _ task_name:task_name() {
      FunctionBlockTask { fb_name, task_name }
     }
    rule prog_cnxn() -> ProgramConfigurationKind =
      dst:symbolic_variable() _ tok(TokenType::Assignment) _ src:prog_data_source() {
        ProgramConfigurationKind::Source(ProgramConnectionSource {
          dst,
          src,
        })
      }
      / src:symbolic_variable() _ tok(TokenType::RightArrow) _ dst:data_sink() {
        ProgramConfigurationKind::Sink(ProgramConnectionSink {
          src,
          dst
        })
      }
    rule prog_data_source() -> ProgramConnectionSourceKind =
      c:constant() { ProgramConnectionSourceKind::Constant(c) }
      / ev:enumerated_value() { ProgramConnectionSourceKind::EnumeratedValue(ev) }
      / gv:global_var_reference() { ProgramConnectionSourceKind::GlobalVarReference(gv) }
      / dv:direct_variable() { ProgramConnectionSourceKind::DirectVariable(dv) }
    rule data_sink() -> ProgramConnectionSinkKind =
      gv:global_var_reference() { ProgramConnectionSinkKind::GlobalVarReference(gv) }
      / dv:direct_variable() { ProgramConnectionSinkKind::DirectVariable(dv) }
    rule instance_specific_initializations() -> Vec<InstanceInitKind> = tok(TokenType::VarConfig) _ init:semisep_oneplus(<instance_specific_init()>) _ tok(TokenType::EndVar) { init }
    rule instance_specific_init() -> InstanceInitKind = instance_specific_init__fb_init() / instance_specific_init__located()
    rule instance_specific_init__located() -> InstanceInitKind = resource_name:resource_name() _ tok(TokenType::Period) _ program_name:program_name() _ tok(TokenType::Period) _ fb_path:periodsep_no_trailing(<identifier()>) _ address:location()? _ tok(TokenType::Colon) _ initializer:located_var_spec_init() {
      InstanceInitKind::LocatedVarInit(Box::new(LocatedVarInit {
        resource_name,
        program_name,
        fb_path,
        address,
        initializer,
      }))
    }
    rule instance_specific_init__fb_init() -> InstanceInitKind = resource_name:resource_name() _ tok(TokenType::Period) _ program_name:program_name() _ tok(TokenType::Period) _ fb_path:periodsep_oneplus_no_trailing(<identifier()>) _ tok(TokenType::Colon) _ type_name:function_block_type_name() _ tok(TokenType::Assignment) _ initializer:structure_initialization() {
      InstanceInitKind::FunctionBlockInit(Box::new(FunctionBlockInit {
        resource_name,
        program_name,
        fb_path,
        // TODO fix me
        fb_name: Id::from(""),
        type_name,
        initializer,
      }))
    }

    // B 2.1 Instruction List
    // TODO this entire section

    // B.3.1 Expressions
    pub rule expression() -> Expr = precedence!{
      // or_expression
      x:(@) _ tok(TokenType::Or) _ y:@ { Expr::compare(CompareOp::Or, x, y) }
      x:(@) _ tok(TokenType::OrElse) _ y:@ { Expr::compare(CompareOp::OrElse, x, y) }
      --
      // xor_expression
      x:(@) _ tok(TokenType::Xor) _ y:@ { Expr::compare(CompareOp::Xor, x, y) }
      --
      // and_expression
      x:(@) _ tok(TokenType::And) _ y:@ { Expr::compare(CompareOp::And, x, y) }
      x:(@) _ tok(TokenType::AndThen) _ y:@ { Expr::compare(CompareOp::AndThen, x, y) }
      --
      // comparison
      x:(@) _ tok(TokenType::Equal)_ y:@ { Expr::compare(CompareOp::Eq, x, y) }
      x:(@) _ tok(TokenType::NotEqual) _ y:@ { Expr::compare(CompareOp::Ne, x, y) }
      --
      // equ_expression
      x:(@) _ tok(TokenType::Less) _ y:@ { Expr::compare(CompareOp::Lt, x, y) }
      x:(@) _ tok(TokenType::Greater)_ y:@ { Expr::compare(CompareOp::Gt, x, y) }
      x:(@) _ tok(TokenType::LessEqual) _ y:@ { Expr::compare(CompareOp::LtEq, x, y) }
      x:(@) _ tok(TokenType::GreaterEqual) _ y:@ { Expr::compare(CompareOp::GtEq, x, y) }
      --
      // add_expression
      x:(@) _ tok(TokenType::Plus) _ y:@ { Expr::binary(Operator::Add, x, y) }
      x:(@) _ tok(TokenType::Minus) _ y:@ { Expr::binary(Operator::Sub, x, y) }
      --
      // multiply_operator
      x:(@) _ tok(TokenType::Star) _ y:@ { Expr::binary(Operator::Mul, x, y) }
      x:(@) _ tok(TokenType::Div)_ y:@ { Expr::binary(Operator::Div, x, y) }
      x:(@) _ tok(TokenType::Mod) _ y:@ { Expr::binary(Operator::Mod, x, y) }
      --
      // power_expression
      x:(@) _ tok(TokenType::Power) _ y:@ { Expr::binary(Operator::Pow, x, y) }
      --
      // unary_expression
      p:unary_expression() { p }
      --
      // primary_expression
      // TODO missing items here
      c:constant() { Expr::new(ExprKind::Const(c)) }
      //ev:enumerated_value()
      v:variable() { Expr::new(ExprKind::Variable(v)) }
      lp:tok(TokenType::LeftParen) _ e:expression() _ rp:tok(TokenType::RightParen) { Expr::new(ExprKind::Expression(Box::new(e))).with_span(SourceSpan::join(&lp.span, &rp.span)) }
      f:function_expression() { f }
    }
    rule unary_expression() -> Expr = unary:unary_operator()? _ expr:primary_expression() carets:(_ c:tok(TokenType::Caret) { c })* {
      let mut result = expr;
      for caret in &carets {
        let span = SourceSpan::join(&result.span, &caret.span);
        result = Expr::new(ExprKind::Deref(Box::new(result))).with_span(span);
      }
      if let Some((op, op_span)) = unary {
        let span = SourceSpan::join(&op_span, &result.span);
        return Expr::unary(op, result).with_span(span);
      }
      result
    }
    // The operator's span comes back with it: `UnaryExpr` holds only the
    // operator kind, so this is the last point at which where the operator
    // was written is still known.
    //
    // Unary plus is an extension (IEC 61131-3 has only `-` and `NOT`); the
    // grammar recognizes it unconditionally and the analyzer gates it on
    // `allow_unary_plus` (ADR-0040). A plus sign written directly against
    // decimal digits (`+5`, `+0.5`) is the sign of a standard signed literal
    // (`signed_integer`, `real_literal`), not a unary plus, so it is left
    // for `constant()`.
    rule unary_operator() -> (UnaryOp, SourceSpan) = t:tok(TokenType::Minus) {(UnaryOp::Neg, t.span.clone())} / t:tok(TokenType::Plus) !(tok(TokenType::Digits) / tok(TokenType::FixedPoint) / tok(TokenType::FloatingPoint)) {(UnaryOp::Pos, t.span.clone())} / t:tok(TokenType::Not) {(UnaryOp::Not, t.span.clone())}
    rule primary_expression() -> Expr
      = constant:constant() {
          Expr::new(ExprKind::Const(constant))
        }
      // `Type#value` (IEC 61131-3 2.3.3.1). A bare value is a name like any
      // other until the analyzer resolves it (`LateBound` below). After
      // `constant()`, which owns `INT#5` and `BOOL#TRUE`.
      / value:enumerated_value__qualified() {
          Expr::new(ExprKind::EnumeratedValue(value))
        }
      / start:tok(TokenType::Ref) _ tok(TokenType::LeftParen) _ v:variable() _ end:tok(TokenType::RightParen) {
          Expr::new(ExprKind::Ref(Box::new(v))).with_span(SourceSpan::join(&start.span, &end.span))
        }
      / t:tok(TokenType::Null) {
          Expr::new(ExprKind::Null(t.span.clone()))
        }
      // Before `variable()`: `m.GetSpeed` is also a valid structured
      // variable, so the call has to be tried first.
      / call:call_expression() {
          call
        }
      // `variable_identifier`, not `identifier`: a keyword accepted as a
      // name (`On` of `TYPE M : (Off, On)`) may be an enumerated value too.
      / id:variable_identifier() _ !(tok(TokenType::LeftParen) / tok(TokenType::LeftBracket) / tok(TokenType::Period) / tok(TokenType::Caret)) {
        Expr::new(ExprKind::LateBound(LateBound{ value: id }))
      }
      / variable:variable() {
        Expr::new(ExprKind::Variable(variable))
      }
      // OOP extension: `THIS` alone, a pointer to the instance. After
      // `variable()`, which owns `THIS^`. The token only reaches the parser
      // when `allow_fb_inheritance` is set, as for `self_ref`.
      / t:tok(TokenType::This) {
        Expr::new(ExprKind::This(ThisPointer { position: t.span.clone() }))
      }
      / lp:tok(TokenType::LeftParen) _ expression:expression() _ rp:tok(TokenType::RightParen) {
        expression.with_span(SourceSpan::join(&lp.span, &rp.span))
      }
    // A call that has a value: of a function (`F(x)`, and a function block's
    // own method called by its bare name) or of a method (`fb.M(x)`).
    rule call_expression() -> Expr =
      function:function_expression() {
        function
      }
      / call:method_call() {
        let span = call.span();
        Expr::new(ExprKind::MethodCall(call)).with_span(span)
      }
    rule function_expression() -> Expr = sizeof_type_name() / name:function_name() _ tok(TokenType::LeftParen) _ params:param_assignments() _ end:tok(TokenType::RightParen) {
      let span = SourceSpan::join(&name.span, &end.span);
      Expr::new(ExprKind::Function(Function::new(name, params))).with_span(span)
    }

    // CODESYS / TwinCAT extension: `SIZEOF(BOOL)` names a type rather than a
    // value. `SIZEOF` is not a keyword, so it is matched as the function call
    // it otherwise is. The closing parenthesis has to follow the type, so
    // `SIZEOF(INT#5)` is still a call on a typed literal, and a type name is
    // still a syntax error everywhere else.
    // See `specs/design/adr-and-pointer-to.md`.
    rule sizeof_type_name() -> Expr = name:contextual_keyword("SIZEOF") _ tok(TokenType::LeftParen) _ type_name:sized_type_name() _ end:tok(TokenType::RightParen) {
      let span = SourceSpan::join(&name.span, &end.span);
      let function_name = Id::from(name.text.as_str()).with_position(name.span.clone());
      let operand = ParamAssignmentKind::positional(ExprKind::TypeName(type_name));
      Expr::new(ExprKind::Function(Function::new(function_name, vec![operand]))).with_span(span)
    }
    // The elementary types `SIZEOF` takes by name. `STRING` and `WSTRING` are
    // not here: their size follows the default string length policy, and
    // taking them by name has not been decided. `BIT` is not here because
    // no documentation of its size was found.
    rule sized_type_name() -> TypeName = !(tok(TokenType::String) / tok(TokenType::WString) / tok(TokenType::Bit)) type_name:elementary_type_name() { type_name }

    // B.3.2 Statements
    pub rule statement_list() -> Vec<StmtKind> = items:statements_or_empty()+ {
      flatten_statements(items)
    }
    rule statements_or_empty() -> StatementsOrEmpty = _ tok(TokenType::Semicolon) _ { StatementsOrEmpty::Empty() } / s:semisep(<statement()>) { StatementsOrEmpty::Statements(s)}
    rule statement() -> StmtKind = assignment_statement() / selection_statement() / iteration_statement() / subprogram_control_statement()

    // B.3.2.1 Assignment statements
    pub rule assignment_statement() -> StmtKind =
      // TwinCAT / CODESYS reference binding to a call: `r REF= f.M()` binds
      // `r` to the reference the call returns, so the value is the call
      // itself, not `REF()` of it. Tried before the variable form below,
      // which would otherwise take `f.M` and stop at `(`.
      // See `specs/design/reference-to-twincat.md`.
      target:variable() _ eq:ref_bind_op() _ call:call_expression() {
        StmtKind::Assignment(Assignment {
          target,
          deref: false,
          ref_bind: true,
          set_bind: false,
          reset_bind: false,
          value: call,
          span: eq.span.clone(),
        })
      }
      // TwinCAT / CODESYS reference binding: `r REF= x` binds the reference `r`
      // to variable `x`, equivalent to the IEC `r := REF(x)`. It lowers to the
      // same `ExprKind::Ref` value, so it reuses the entire reference backend.
      / target:variable() _ eq:ref_bind_op() _ referent:variable() {
        StmtKind::Assignment(Assignment {
          target,
          deref: false,
          ref_bind: true,
          set_bind: false,
          reset_bind: false,
          value: Expr::new(ExprKind::Ref(Box::new(referent))),
          span: eq.span.clone(),
        })
      }
      // TwinCAT/CODESYS set/reset binding: `x S= cond` sets `x` TRUE when
      // `cond` is TRUE and leaves it unchanged otherwise (never clears it);
      // `R=` is the mirror. See issue #1680.
      / target:variable() _ eq:set_bind_op() _ expr:expression() {
        StmtKind::Assignment(Assignment {
          target,
          deref: false,
          ref_bind: false,
          set_bind: true,
          reset_bind: false,
          value: expr,
          span: eq.span.clone(),
        })
      }
      / target:variable() _ eq:reset_bind_op() _ expr:expression() {
        StmtKind::Assignment(Assignment {
          target,
          deref: false,
          ref_bind: false,
          set_bind: false,
          reset_bind: true,
          value: expr,
          span: eq.span.clone(),
        })
      }
      // A store through a reference: `p^ := v`, and through a reference a
      // reference refers to, `pp^^ := v`. The last caret is the store
      // through the reference; each caret before it dereferences the
      // variable, so the target of `pp^^ := v` is the variable `pp^`.
      / var:variable() carets:(_ c:tok(TokenType::Caret) { c })+ _ assign:tok(TokenType::Assignment) _ expr:expression() {
        let target = carets.iter().skip(1).fold(var, |var, _| var.dereferenced());
        StmtKind::Assignment(Assignment {
          target,
          deref: true,
          ref_bind: false,
          set_bind: false,
          reset_bind: false,
          value: expr,
          span: assign.span.clone(),
        })
      }
      / var:variable() _ assign:tok(TokenType::Assignment) _ expr:expression() {
        StmtKind::Assignment(Assignment {
          target: var,
          deref: false,
          ref_bind: false,
          set_bind: false,
          reset_bind: false,
          value: expr,
          span: assign.span.clone(),
        })
      }

    // B.3.2.2 Subprogram control statements
    rule subprogram_control_statement() -> StmtKind = m:method_invocation() { m } / fb:fb_invocation() { fb } / b:base_body_call() { b } / start:tok(TokenType::Return) _ tok(TokenType::LeftParen) _ expr:expression() _ end:tok(TokenType::RightParen) {
      // TwinCAT: `RETURN(cond)` returns only when `cond` is TRUE. The
      // argument is not a return value, so it is the same as an IF.
      StmtKind::If(If {
        expr,
        body: vec![StmtKind::Return],
        else_ifs: vec![],
        else_body: vec![],
        span: SourceSpan::join(&start.span, &end.span),
      })
    }
    / tok(TokenType::Return) { StmtKind::Return }
    rule fb_invocation() -> StmtKind = instance:fb_instance() _ tok(TokenType::LeftParen) _ params:param_assignments() _ end:tok(TokenType::RightParen) {
      let span = SourceSpan::join(&instance.span(), &end.span);
      StmtKind::FbCall(FbCall {
        instance,
        params,
        position: span,
      })
    }
    // The instance a function block call runs: a name; the instance a
    // pointer or reference refers to (`p^`, `gvl.p^`, `ps[i]^`), which is any
    // variable reference followed by carets; or an element of an array of
    // instances (`timers[i]`, `grid[i, j]`, `gvl.timers[i]`), which is any
    // variable reference that ends in a subscript. A reference that ends in
    // a field is a method call, which `method_call` takes first.
    //
    // Edition 3 calls `FB_Instance_Name`, a name that `^` may dereference, so
    // the caret form needs no gate of its own: what it dereferences needs a
    // `REF_TO` or `POINTER TO` type, which their own flags gate. Neither
    // edition calls an element, so `rule_array_element_fb_call_allowed`
    // enforces `--allow-array-element-fb-call` for a subscript (ADR-0040).
    // The trailing carets are taken here because `symbolic_variable` leaves a
    // trailing caret to `unary_expression`.
    rule fb_instance() -> InstancePath = v:symbolic_variable() carets:(_ c:tok(TokenType::Caret) { c })+ {?
      let v = carets.iter().fold(v, |v, _| SymbolicVariableKind::Deref(DerefVariable { variable: Box::new(v) }));
      InstancePath::from_variable(v).ok_or("dereference")
    }
    / v:symbolic_variable() {?
      if !matches!(v, SymbolicVariableKind::Array(_)) {
        return Err("array element");
      }
      InstancePath::from_variable(v).ok_or("array element")
    }
    / name:fb_name() { InstancePath::named(name) }
    // OOP extension: `receiver.MethodName(args)` (ADR-0041 Phase 1),
    // shared by the statement form below and the expression form in
    // `primary_expression`, so the receiver grammar is in one place.
    //
    // The receiver is any variable reference that ends where the method
    // name begins: `m`, `THIS^`, `axis.drive`, `motors[i]`, `p^`, `ps[i]^`.
    // The whole chain is parsed as a variable, and its last field is the
    // method. A chain that does not end in a field (`a[i](...)`, `a.3(...)`)
    // is not a method call, so the action fails and the alternatives after
    // this one are tried. The shape was a syntax error before, so this is
    // purely additive and needs no dialect gating of its own: the METHOD
    // declarations a call resolves to are gated by `allow_fb_inheritance`,
    // and a receiver through `^` needs a pointer or reference type, which
    // their own flags gate.
    rule method_call() -> MethodCall = v:symbolic_variable() _ tok(TokenType::LeftParen) _ params:param_assignments() _ end:tok(TokenType::RightParen) {?
      let SymbolicVariableKind::Structured(StructuredVariable { record, field: method }) = v else {
        return Err("method call");
      };
      let receiver = InstancePath::from_variable(*record).ok_or("method call receiver")?;
      let span = SourceSpan::join(&receiver.span(), &end.span);
      Ok(MethodCall {
        receiver,
        method,
        params,
        position: span,
      })
    }
    rule method_invocation() -> StmtKind = call:method_call() { StmtKind::MethodCall(call) }
    // OOP extension: `SUPER^();` calls the body of the block the enclosing
    // block extends. Gated at the token level, as `self_ref` is. Only the
    // empty argument list is accepted: an argument passed this way is not
    // known to be accepted by any target (ADR-0036).
    rule base_body_call() -> StmtKind = base:super_ref() _ tok(TokenType::LeftParen) _ end:tok(TokenType::RightParen) {
      let position = SourceSpan::join(&base.position, &end.span);
      StmtKind::BaseBodyCall(BaseBodyCall { base, position })
    }
    // TODO this needs much more
    // The argument list of a call. TwinCAT writes an argument with no value
    // (`b :=,` for an input, `Error=> ,` for an output) when it is left
    // unconnected, and may leave a comma before the closing parenthesis. Such
    // an argument is the same as one that is not written, so it is dropped here.
    rule param_assignments() -> Vec<ParamAssignmentKind> = items:param_assignment_or_omitted() ** (_ tok(TokenType::Comma) _) trailing:(_ c:tok(TokenType::Comma) { c })? {?
      if trailing.is_some() && items.is_empty() {
        return Err("argument before ','");
      }
      Ok(items.into_iter().flatten().collect())
    }
    rule param_assignment_or_omitted() -> Option<ParamAssignmentKind> =
      variable_name() _ (tok(TokenType::Assignment) / tok(TokenType::RightArrow)) &(_ (tok(TokenType::Comma) / tok(TokenType::RightParen))) { None }
      / p:param_assignment() { Some(p) }
    rule param_assignment() -> ParamAssignmentKind = not:(tok(TokenType::Not) {})? _ src:variable_name() _ tok(TokenType::RightArrow) _ tgt:variable() {
      ParamAssignmentKind::Output (
        Output{
        not: not.is_some(),
        src,
        tgt,
        value: None,
      })
    } / name:(n:variable_name() _ tok(TokenType::Assignment) { n })? _ expr:expression() {
      match name {
        Some(n) => {
          ParamAssignmentKind::NamedInput(NamedInput {name: n, expr} )
        },
        None => {
          ParamAssignmentKind::PositionalInput(PositionalInput { expr })
        }
      }
    }

    // B.3.2.3 Selection statements
    rule selection_statement() -> StmtKind = if_statement() / case_statement()
    rule if_statement() -> StmtKind = start:tok(TokenType::If) _ expr:expression() _ tok(TokenType::Then) _ body:statement_list()? _ else_ifs:(tok(TokenType::Elsif) _ expr:expression() _ tok(TokenType::Then) _ body:statement_list() {ElseIf{expr, body}}) ** _ _ else_body:(tok(TokenType::Else) _ e:statement_list() { e })? _ end:tok(TokenType::EndIf) {
      StmtKind::If(If {
        expr,
        body: body.unwrap_or_default(),
        else_ifs,
        else_body: else_body.unwrap_or_default(),
        span: SourceSpan::join(&start.span, &end.span),
      })
    }
    rule case_statement() -> StmtKind = start:tok(TokenType::Case) _ selector:expression() _ tok(TokenType::Of) _ cases:case_element() ** _ _ else_body:(tok(TokenType::Else) _ e:statement_list() { e })? _ end:tok(TokenType::EndCase) {
      StmtKind::Case(Case {
        selector,
        statement_groups: cases,
        else_body: else_body.unwrap_or_default(),
        span: SourceSpan::join(&start.span, &end.span),
      })
    }
    rule case_element() -> CaseStatementGroup = selectors:case_list() _ tok(TokenType::Colon) _ statements:statement_list() {
      CaseStatementGroup {
        selectors,
        statements,
      }
    }
    rule case_list() -> Vec<CaseSelectionKind> = cases_list:case_list_element() ++ (_ tok(TokenType::Comma) _) { cases_list }
    rule case_list_element() -> CaseSelectionKind = sr:case_label_range() {CaseSelectionKind::Subrange(sr)} / typed:typed_integer() {CaseSelectionKind::TypedInteger(typed)} / si:signed_integer() {CaseSelectionKind::SignedInteger(si)} / ev:enumerated_value() {CaseSelectionKind::EnumeratedValue(ev)} / bsl:case_bit_string_literal() {CaseSelectionKind::BitStringLiteral(bsl)}
    // A radix-prefixed bit-string literal used as a CASE label (e.g.
    // `16#D012:`, `2#1010:`) -- a real grammar gap, not a stdlib gap.
    // Deliberately narrower than the general bit_string_literal() rule,
    // which also falls back to a bare decimal integer() -- including
    // that fallback here would create a PEG ordering hazard with
    // signed_integer() (a plain "5:" label could start matching as a
    // BitStringLiteral instead of a SignedInteger). Radix-prefixed
    // literals are already lexically distinct tokens from plain decimal
    // digits, so this alternative can only ever fire for the genuinely
    // new shape.
    rule case_bit_string_literal() -> BitStringLiteral = value:radix_integer() {
      BitStringLiteral { value, data_type: None }
    }

    // B.3.2.4 Iteration statements
    rule iteration_statement() -> StmtKind = f:for_statement() {StmtKind::For(f)} / w:while_statement() {StmtKind::While(w)} / r:repeat_statement() {StmtKind::Repeat(r)} / exit_statement() / continue_statement()
    rule for_statement() -> For = start:tok(TokenType::For) _ control:control_variable() _ tok(TokenType::Assignment) _ range:for_list() _ tok(TokenType::Do) _ body:statement_list() _ end:tok(TokenType::EndFor) {
      For {
        control,
        from: range.0,
        to: range.1,
        step: range.2,
        body,
        span: SourceSpan::join(&start.span, &end.span),
      }
    }
    // IEC 61131-3 counts with a plain identifier. An element of an array
    // (`FOR o[1] := ...`) is recognized here unconditionally, and
    // `rule_for_control_allowed` enforces `--allow-array-element-for-control`
    // for it (ADR-0040).
    rule control_variable() -> SymbolicVariableKind = name:variable_identifier() subscripts:(_ s:subscript_list() { s })? {
      let named = SymbolicVariableKind::Named(NamedVariable { name });
      match subscripts {
        Some(subscripts) => SymbolicVariableKind::Array(ArrayVariable { subscripted_variable: Box::new(named), subscripts }),
        None => named,
      }
    }
    rule for_list() -> (Expr, Expr, Option<Expr>) = from:expression() _ tok(TokenType::To) _ to:expression() _ step:(tok(TokenType::By) _ s:expression() { s })? { (from, to, step) }
    rule while_statement() -> While = start:tok(TokenType::While) _ condition:expression() _ tok(TokenType::Do) _ body:statement_list() _ end:tok(TokenType::EndWhile) {
      While {
        condition,
        body,
        span: SourceSpan::join(&start.span, &end.span),
      }
    }
    rule repeat_statement() -> Repeat = start:tok(TokenType::Repeat) _ body:statement_list() _ tok(TokenType::Until) _ until:expression() _ end:tok(TokenType::EndRepeat) {
      Repeat {
        until,
        body,
        span: SourceSpan::join(&start.span, &end.span),
      }
    }
    rule exit_statement() -> StmtKind = t:tok(TokenType::Exit) { StmtKind::Exit(t.span.clone()) }
    rule continue_statement() -> StmtKind = t:tok(TokenType::Continue) { StmtKind::Continue(t.span.clone()) }
  }
}
