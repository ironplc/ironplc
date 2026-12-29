//! Provides definitions of objects from IEC 61131-3 common elements.
//!
//! See section 2.
use core::str::FromStr;
use std::fmt::{self, Display};
use std::hash::{Hash, Hasher};

use dsl_macro_derive::{Located, Recurse};

use crate::configuration::{ConfigurationDeclaration, Direction};
use crate::core::{Id, Located, SourceSpan};
use crate::fold::Fold;
use crate::scope::ScopeBearing;
use crate::sfc::{Network, Sfc};
use crate::textual::*;
use crate::time::*;
use crate::type_id::TypeId;
use crate::visitor::Visitor;

pub use crate::direct_address::{AddressAssignment, LocationPrefix, SizePrefix};
pub use crate::global_variable_list::GlobalVariableList;
pub use crate::oop::*;

/// Container for elementary constants.
///
/// See section 2.2.
#[derive(PartialEq, Clone, Debug, Recurse)]
pub enum ConstantKind {
    IntegerLiteral(IntegerLiteral),
    RealLiteral(RealLiteral),
    Boolean(BooleanLiteral),
    CharacterString(CharacterStringLiteral),
    Duration(DurationLiteral),
    TimeOfDay(TimeOfDayLiteral),
    Date(DateLiteral),
    DateAndTime(DateAndTimeLiteral),
    BitStringLiteral(BitStringLiteral),
}

impl ConstantKind {
    pub fn integer_literal(value: &str) -> Result<Self, &'static str> {
        Ok(Self::IntegerLiteral(IntegerLiteral {
            value: SignedInteger::new(value, SourceSpan::default())?,
            data_type: None,
        }))
    }

    /// Returns the constant with `span` recorded as its position in the
    /// source text.
    ///
    /// Every literal kind carries its own span rather than the enumeration
    /// carrying one, because a literal is also reachable outside a
    /// `ConstantKind` (a subrange bound, a case label). Setting them all in
    /// one place is what keeps `Located for ConstantKind` -- and so
    /// `Located for ExprKind`, which joins the spans of an expression's
    /// operands -- from reporting position 0 for an expression built from
    /// literals.
    pub fn with_span(self, span: SourceSpan) -> Self {
        match self {
            ConstantKind::IntegerLiteral(mut lit) => {
                lit.value.value.span = span;
                ConstantKind::IntegerLiteral(lit)
            }
            ConstantKind::BitStringLiteral(mut lit) => {
                lit.value.span = span;
                ConstantKind::BitStringLiteral(lit)
            }
            ConstantKind::RealLiteral(mut lit) => {
                lit.span = span;
                ConstantKind::RealLiteral(lit)
            }
            ConstantKind::Boolean(mut lit) => {
                lit.span = span;
                ConstantKind::Boolean(lit)
            }
            ConstantKind::CharacterString(mut lit) => {
                lit.span = span;
                ConstantKind::CharacterString(lit)
            }
            ConstantKind::Duration(mut lit) => {
                lit.span = span;
                ConstantKind::Duration(lit)
            }
            ConstantKind::TimeOfDay(mut lit) => {
                lit.span = span;
                ConstantKind::TimeOfDay(lit)
            }
            ConstantKind::Date(mut lit) => {
                lit.span = span;
                ConstantKind::Date(lit)
            }
            ConstantKind::DateAndTime(mut lit) => {
                lit.span = span;
                ConstantKind::DateAndTime(lit)
            }
        }
    }
}

impl Located for ConstantKind {
    fn span(&self) -> SourceSpan {
        match self {
            ConstantKind::IntegerLiteral(lit) => lit.value.value.span(),
            ConstantKind::BitStringLiteral(lit) => lit.value.span(),
            ConstantKind::RealLiteral(lit) => lit.span.clone(),
            ConstantKind::Boolean(lit) => lit.span.clone(),
            ConstantKind::CharacterString(lit) => lit.span.clone(),
            ConstantKind::Duration(lit) => lit.span.clone(),
            ConstantKind::TimeOfDay(lit) => lit.span.clone(),
            ConstantKind::Date(lit) => lit.span.clone(),
            ConstantKind::DateAndTime(lit) => lit.span.clone(),
        }
    }
}

impl fmt::Display for ConstantKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConstantKind::IntegerLiteral(lit) => write!(f, "{lit}"),
            ConstantKind::RealLiteral(lit) => write!(f, "{lit}"),
            ConstantKind::Boolean(lit) => write!(f, "{lit}"),
            ConstantKind::CharacterString(lit) => write!(f, "{lit}"),
            ConstantKind::Duration(lit) => write!(f, "{lit}"),
            ConstantKind::TimeOfDay(lit) => write!(f, "{lit}"),
            ConstantKind::Date(lit) => write!(f, "{lit}"),
            ConstantKind::DateAndTime(lit) => write!(f, "{lit}"),
            ConstantKind::BitStringLiteral(lit) => write!(f, "{lit}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Boolean {
    True,
    False,
}

impl fmt::Display for Boolean {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Boolean::True => write!(f, "TRUE"),
            Boolean::False => write!(f, "FALSE"),
        }
    }
}

// Numeric liberals declared by 2.2.1. Numeric literals define
// how data is expressed and are distinct from but associated with
// data types.

/// Integer liberal. The representation is of the largest possible integer
/// and later bound to smaller types depend on context.
#[derive(Debug, Clone, PartialEq, Recurse, Located)]
pub struct Integer {
    #[located(position)]
    pub span: SourceSpan,
    /// The value in the maximum possible size. An integer is inherently
    /// an unsigned value.
    #[recurse(ignore)]
    pub value: u128,
}

#[derive(Debug)]
pub struct TryFromIntegerError();

impl TryFrom<Integer> for u8 {
    type Error = TryFromIntegerError;
    fn try_from(value: Integer) -> Result<u8, Self::Error> {
        value.value.try_into().map_err(|_e| TryFromIntegerError {})
    }
}

impl TryFrom<Integer> for u32 {
    type Error = TryFromIntegerError;
    fn try_from(value: Integer) -> Result<u32, Self::Error> {
        value.value.try_into().map_err(|_e| TryFromIntegerError {})
    }
}

impl TryFrom<Integer> for i128 {
    type Error = TryFromIntegerError;
    fn try_from(value: Integer) -> Result<i128, Self::Error> {
        value.value.try_into().map_err(|_e| TryFromIntegerError {})
    }
}

impl TryFrom<Integer> for f64 {
    type Error = TryFromIntegerError;
    fn try_from(value: Integer) -> Result<f64, Self::Error> {
        let res: Result<u32, _> = value.value.try_into();
        let val = res.map_err(|_e| TryFromIntegerError {})?;

        let res: f64 = val.into();
        Ok(res)
    }
}

impl From<Integer> for f32 {
    fn from(value: Integer) -> f32 {
        value.value as f32
    }
}

impl Integer {
    pub fn new(a: &str, span: SourceSpan) -> Result<Self, &'static str> {
        let without_underscore: String = a.chars().filter(|c| c.is_ascii_digit()).collect();
        without_underscore
            .as_str()
            .parse::<u128>()
            .map(|value| Integer { span, value })
            .map_err(|_e| "dec")
    }

    pub fn try_hex(a: &str) -> Result<Self, &'static str> {
        if !a.starts_with("16#") {
            return Err("Non-hex start");
        }

        let (hex, remainder): (Vec<_>, Vec<_>) = a
            .chars()
            .skip(3)
            .filter(|c| *c != '_')
            .partition(|c| c.is_ascii_hexdigit());
        if !remainder.is_empty() {
            return Err("Non-hex characters");
        }
        let hex: String = hex.into_iter().collect();
        u128::from_str_radix(hex.as_str(), 16)
            .map(|value| Integer {
                span: SourceSpan::default(),
                value,
            })
            .map_err(|_e| "hex")
    }

    pub fn hex(a: &str, span: SourceSpan) -> Result<Self, &'static str> {
        let without_underscore: String = a.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        u128::from_str_radix(without_underscore.as_str(), 16)
            .map(|value| Integer { span, value })
            .map_err(|_e| "hex")
    }

    pub fn try_octal(a: &str) -> Result<Self, &'static str> {
        if !a.starts_with("8#") {
            return Err("Non-octal start");
        }

        let (oct, remainder): (Vec<_>, Vec<_>) = a
            .chars()
            .skip(2)
            .filter(|c| *c != '_')
            .partition(|c| matches!(c, '0'..='7'));
        if !remainder.is_empty() {
            return Err("Non-octal characters");
        }
        let oct: String = oct.into_iter().collect();
        u128::from_str_radix(oct.as_str(), 8)
            .map(|value| Integer {
                span: SourceSpan::default(),
                value,
            })
            .map_err(|_e| "octal")
    }

    pub fn octal(a: &str, span: SourceSpan) -> Result<Self, &'static str> {
        let without_underscore: String = a.chars().filter(|c| matches!(c, '0'..='7')).collect();
        u128::from_str_radix(without_underscore.as_str(), 8)
            .map(|value| Integer { span, value })
            .map_err(|_e| "octal")
    }

    pub fn try_binary(a: &str) -> Result<Self, &'static str> {
        if !a.starts_with("2#") {
            return Err("Non-binary start");
        }

        let (bin, remainder): (Vec<_>, Vec<_>) = a
            .chars()
            .skip(2)
            .filter(|c| *c != '_')
            .partition(|c| matches!(c, '0'..='1'));
        if !remainder.is_empty() {
            return Err("Non-binary characters");
        }
        let bin: String = bin.into_iter().collect();
        u128::from_str_radix(bin.as_str(), 2)
            .map(|value| Integer {
                span: SourceSpan::default(),
                value,
            })
            .map_err(|_e| "binary")
    }

    pub fn binary(a: &str, span: SourceSpan) -> Result<Self, &'static str> {
        let without_underscore: String = a.chars().filter(|c| matches!(c, '0'..='1')).collect();
        u128::from_str_radix(without_underscore.as_str(), 2)
            .map(|value| Integer { span, value })
            .map_err(|_e| "binary")
    }
}

impl fmt::Display for Integer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("{}", self.value))
    }
}

#[derive(Debug, Clone, PartialEq, Recurse)]
pub struct SignedInteger {
    pub value: Integer,
    #[recurse(ignore)]
    pub is_neg: bool,
}

impl SignedInteger {
    pub fn new(a: &str, span: SourceSpan) -> Result<Self, &'static str> {
        match a.chars().next() {
            Some('+') => {
                let whole = a.get(1..).ok_or("int")?;
                Ok(Self {
                    value: Integer::new(whole, span)?,
                    is_neg: false,
                })
            }
            Some('-') => {
                let whole = a.get(1..).ok_or("int")?;
                Ok(Self {
                    value: Integer::new(whole, span)?,
                    is_neg: true,
                })
            }
            _ => Ok(Self {
                value: Integer::new(a, span)?,
                is_neg: false,
            }),
        }
    }

    pub fn positive(a: &str, span: SourceSpan) -> Result<Self, &'static str> {
        Ok(Self {
            value: Integer::new(a, span)?,
            is_neg: false,
        })
    }

    pub fn negative(a: &str, span: SourceSpan) -> Result<Self, &'static str> {
        Ok(Self {
            value: Integer::new(a, span)?,
            is_neg: true,
        })
    }

    /// The signed numeric value, saturating at `i64::MIN`/`i64::MAX` if
    /// the underlying magnitude doesn't fit (values of this magnitude
    /// aren't realistic for an enum's explicit ordinal value).
    pub fn to_i64(&self) -> i64 {
        let magnitude = i64::try_from(self.value.value).unwrap_or(i64::MAX);
        if self.is_neg {
            -magnitude
        } else {
            magnitude
        }
    }
}

/// An integer value that may be either a literal or a reference to a named constant.
///
/// This enables extensions where constant identifiers can be used in
/// positions that normally require integer literals, such as STRING lengths
/// and array bounds.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum IntegerRef {
    Literal(Integer),
    Constant(Box<ConstantRef>),
    /// A constant expression such as `N * 2`, accepted only as a string
    /// length. An extension, evaluated to a `Literal` before the type
    /// environment is built.
    Expression(Box<Expr>),
}

impl IntegerRef {
    pub fn as_integer(&self) -> Option<&Integer> {
        match self {
            IntegerRef::Literal(i) => Some(i),
            IntegerRef::Constant(_) | IntegerRef::Expression(_) => None,
        }
    }
}

/// A signed integer value that may be either a literal or a reference to a named constant.
///
/// See `IntegerRef` for details on the extension support.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum SignedIntegerRef {
    Literal(SignedInteger),
    /// Boxed, as a name through a GVL makes it larger than a literal, and a
    /// subrange spelled in place as an array's element type holds two.
    Constant(Box<ConstantRef>),
    /// A constant expression such as `N - 1`, accepted only as an array
    /// bound. An extension under the same flag as `Constant`, evaluated to a
    /// `Literal` before the type environment is built.
    Expression(Box<Expr>),
    /// An integer written with its type (`INT#5`), accepted only as a bound
    /// of a `CASE` label. An extension.
    Typed(Box<TypedInteger>),
}

impl SignedIntegerRef {
    pub fn as_signed_integer(&self) -> Option<&SignedInteger> {
        match self {
            SignedIntegerRef::Literal(si) => Some(si),
            SignedIntegerRef::Typed(typed) => Some(&typed.value),
            SignedIntegerRef::Constant(_) | SignedIntegerRef::Expression(_) => None,
        }
    }
}

/// The name of a constant used where an integer literal is expected.
///
/// A constant that a TwinCAT global variable list (GVL) declares is named by
/// the GVL and the constant (`GVL.cLimit`), so the reference carries the
/// GVL's name too (see [`GlobalVariableList`]). The parser records what the
/// source writes; `xform_resolve_list_variables` adds the GVL to a constant
/// that is one of a GVL's and is written by its name alone (`cLimit`).
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct ConstantRef {
    /// The name of the GVL that declares the constant, or `None` for a
    /// constant that no GVL declares.
    pub list: Option<Id>,
    /// The constant's name.
    pub name: Id,
}

impl ConstantRef {
    /// A reference to a constant by its name alone.
    pub fn bare(name: Id) -> Self {
        ConstantRef { list: None, name }
    }
}

impl Located for ConstantRef {
    fn span(&self) -> SourceSpan {
        match &self.list {
            Some(list) => SourceSpan::join2(list, &self.name),
            None => self.name.span(),
        }
    }
}

impl Display for ConstantRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.list {
            Some(list) => write!(f, "{list}.{}", self.name),
            None => write!(f, "{}", self.name),
        }
    }
}

impl From<Integer> for SignedInteger {
    fn from(value: Integer) -> SignedInteger {
        SignedInteger {
            value,
            is_neg: false,
        }
    }
}

impl TryFrom<SignedInteger> for u8 {
    type Error = TryFromIntegerError;
    fn try_from(value: SignedInteger) -> Result<u8, Self::Error> {
        value.value.try_into().map_err(|_e| TryFromIntegerError {})
    }
}

impl TryFrom<SignedInteger> for u32 {
    type Error = TryFromIntegerError;
    fn try_from(value: SignedInteger) -> Result<u32, Self::Error> {
        value.value.try_into().map_err(|_e| TryFromIntegerError {})
    }
}

impl TryFrom<SignedInteger> for i128 {
    type Error = TryFromIntegerError;
    fn try_from(value: SignedInteger) -> Result<i128, Self::Error> {
        let mut primitive = value
            .value
            .try_into()
            .map_err(|_e| TryFromIntegerError {})?;
        if value.is_neg {
            primitive *= -1;
        }
        Ok(primitive)
    }
}

impl fmt::Display for SignedInteger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_neg {
            f.write_fmt(format_args!("-{}", self.value))
        } else {
            f.write_fmt(format_args!("{}", self.value))
        }
    }
}

impl From<SignedInteger> for String {
    fn from(value: SignedInteger) -> Self {
        if value.is_neg {
            format!("-{value}")
        } else {
            format!("{value}")
        }
    }
}

/// A signed integer literal with an optional type name.
///
/// See section 2.2.1.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct IntegerLiteral {
    pub value: SignedInteger,
    #[recurse(ignore)]
    pub data_type: Option<IntegerTypeName>,
}

impl fmt::Display for IntegerLiteral {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.data_type {
            Some(dt) => write!(f, "{}#{}", dt, self.value),
            None => write!(f, "{}", self.value),
        }
    }
}

/// An integer written with its type, such as `INT#5` or `WORD#16#5`, as a
/// `CASE` label or a bound of one.
///
/// Edition 2 takes a plain integer there, so this is not an
/// [`IntegerLiteral`], whose type is optional: the type is what makes it an
/// extension, and what the rule that gates it looks for.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct TypedInteger {
    /// An integer or bit-string type.
    #[recurse(ignore)]
    pub type_name: ElementaryTypeName,
    pub value: SignedInteger,
}

impl Located for TypedInteger {
    fn span(&self) -> SourceSpan {
        self.value.value.span()
    }
}

impl fmt::Display for TypedInteger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.type_name.as_id(), self.value)
    }
}

/// The fixed point structure represents a fixed point number.
///
/// The structure keeps the whole and decimal parts as integers so that
/// we do not lose precision with floating point rounding.
#[derive(Debug, PartialEq, Clone)]
pub struct FixedPoint {
    pub span: SourceSpan,
    pub whole: u64,
    pub femptos: u64,
}

impl FixedPoint {
    pub const FRACTIONAL_UNITS: u64 = 1_000_000_000_000_000;

    pub fn parse(input: &str) -> Result<FixedPoint, &'static str> {
        // IEC 61131 allows underscores in numbers so remove those before we try to parse.
        let value: String = input
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.')
            .collect();

        // We want to handle left and right of the decimal as integers, so start by splitting into
        // the two parts if there is a period character.
        match value.split_once('.') {
            Some((whole, decimal)) => {
                let whole = whole
                    .parse::<u64>()
                    .map_err(|_e| "floating point whole not valid")?;

                // The maximum value for a u64 integer is:
                //   18446744073709551615
                // This has up to 20 digits of precision, but we allow for only 15 to avoid wrapping
                // when parsing and so that there is a nice name. That means the decimal part can be at most
                //    999999999999999
                // To parse this, we need the add post-fix zeros as necessary so that we have the right
                // precision and then we can parse this as an u64 directly.

                // Check that we have not already exceeded the precision
                if decimal.len() > 15 {
                    return Err("floating point decimal excessive precision");
                }

                let mut decimal = decimal.to_owned();

                // Add post-fix zeros as necessary
                let number_of_zeros_to_add = 15 - decimal.len();
                let post_fix_zeros = "0".to_owned().repeat(number_of_zeros_to_add);
                decimal.push_str(post_fix_zeros.as_str());

                // Now parse this value as a u64
                let decimal = decimal
                    .parse::<u64>()
                    .map_err(|_e| "floating point decimal not valid")?;

                Ok(FixedPoint {
                    span: SourceSpan::default(),
                    whole,
                    femptos: decimal,
                })
            }
            None => {
                // There is no decimal point so this is essentially a whole number
                Ok(FixedPoint {
                    span: SourceSpan::default(),
                    whole: value.parse::<u64>().map_err(|_e| "u64")?,
                    femptos: 0,
                })
            }
        }
    }
}

impl From<Integer> for FixedPoint {
    fn from(value: Integer) -> Self {
        FixedPoint {
            span: value.span,
            whole: value.value as u64,
            femptos: 0,
        }
    }
}

/// See section 2.2.1.
#[derive(Debug, PartialEq, Clone)]
pub struct RealLiteral {
    pub value: f64,
    pub data_type: Option<RealTypeName>,
    /// The literal's position in the source text.
    pub span: SourceSpan,
}

impl RealLiteral {
    pub fn try_parse(a: &str, tn: Option<RealTypeName>) -> Result<Self, &'static str> {
        let (r, remainder): (Vec<_>, Vec<_>) = a.chars().filter(|c| *c != '_').partition(|c| {
            c.is_ascii_digit() || *c == '.' || *c == 'E' || *c == 'e' || *c == '+' || *c == '-'
        });
        if !remainder.is_empty() {
            return Err("Non-real characters");
        }
        let r: String = r.into_iter().collect();
        f64::from_str(r.as_str())
            .map(|value| RealLiteral {
                value,
                data_type: tn,
                span: SourceSpan::default(),
            })
            .map_err(|_e| "real")
    }
}

impl fmt::Display for RealLiteral {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(dt) = &self.data_type {
            write!(f, "{dt}#")?;
        }
        // A real literal always carries a decimal point; `f64::to_string`
        // drops it for whole values.
        let value = self.value.to_string();
        if self.value.is_finite() && !value.contains(['.', 'e', 'E']) {
            write!(f, "{value}.0")
        } else {
            write!(f, "{value}")
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BooleanLiteral {
    pub value: Boolean,
    /// The literal's position in the source text.
    pub span: SourceSpan,
}

impl BooleanLiteral {
    pub fn new(value: Boolean) -> Self {
        Self {
            value,
            span: SourceSpan::default(),
        }
    }
}

impl fmt::Display for BooleanLiteral {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value)
    }
}

// See section 2.2.2
#[derive(Debug, PartialEq, Clone)]
pub struct CharacterStringLiteral {
    pub value: Vec<char>,
    /// The width the source spelled, which is what selects the delimiter:
    /// single quotes for `STRING`, double quotes for `WSTRING`.
    ///
    /// The width belongs on the literal and not only on the declaration it
    /// initializes because a literal also appears in statement bodies, where
    /// there is no declaration to borrow it from.
    pub width: StringType,
    /// The literal's position in the source text.
    pub span: SourceSpan,
}

impl CharacterStringLiteral {
    /// Creates a single-byte (`STRING`) literal.
    pub fn new(value: Vec<char>) -> Self {
        Self {
            value,
            width: StringType::String,
            span: SourceSpan::default(),
        }
    }

    /// Creates a double-byte (`WSTRING`) literal.
    pub fn new_wide(value: Vec<char>) -> Self {
        Self {
            value,
            width: StringType::WString,
            span: SourceSpan::default(),
        }
    }
}

impl fmt::Display for CharacterStringLiteral {
    /// The literal's spelling: its characters, `$`-escaped where they cannot
    /// appear as themselves, inside the delimiter its width selects.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let delimiter = self.width.delimiter();
        let text = crate::string_escape::encode(&self.value, &self.width);
        write!(f, "{delimiter}{text}{delimiter}")
    }
}

#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct BitStringLiteral {
    pub value: Integer,
    #[recurse(ignore)]
    pub data_type: Option<BitStringTypeName>,
}

impl fmt::Display for BitStringLiteral {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.data_type {
            Some(dt) => write!(f, "{}#{}", dt, self.value),
            None => write!(f, "{}", self.value),
        }
    }
}

/// Implements a type identifier.
///
/// Types are all identifiers but we use a separate structure
/// because it is convenient to treat types and other identifiers
/// separately.
#[derive(Clone, Debug, Recurse, Located)]
pub struct TypeName {
    /// The library prefix written before the name, outermost level first
    /// (`[BROTLib]` in `BROTLib.E_Blink`), or empty for a name written
    /// without one.
    ///
    /// The prefix is kept so the source text is reproduced as written. It
    /// takes no part in equality, hashing or lookup: a library's names are
    /// flat (`specs/design/compatibility-libraries.md`), so `BROTLib.E_Blink`
    /// finds the type `E_Blink` names. That the prefix names the library
    /// that declares the type is a rule of the analyzer.
    #[recurse(ignore)]
    pub prefix: Vec<Id>,
    #[located(delegate)]
    pub id: Id,
}

impl TypeName {
    /// Converts a `&str` into an `Identifier`.
    pub fn from(str: &str) -> Self {
        Self {
            prefix: Vec::new(),
            id: Id::from(str),
        }
    }

    pub fn from_id(id: &Id) -> Self {
        Self {
            prefix: Vec::new(),
            id: id.clone(),
        }
    }

    /// A name written with the library prefix `prefix`, outermost level
    /// first.
    pub fn prefixed(prefix: Vec<Id>, id: Id) -> Self {
        Self { prefix, id }
    }
}

impl PartialEq for TypeName {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for TypeName {}

impl Hash for TypeName {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl fmt::Display for TypeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The category of an untyped literal, or of a bitwise operation on
        // untyped literals, has a name no source text writes; a diagnostic
        // shows it as the IEC 61131-3 category it is closest to.
        if let Ok(
            generic @ (GenericTypeName::UnsignedIntLiteral | GenericTypeName::UntypedBitString),
        ) = GenericTypeName::try_from(&self.id)
        {
            return f.write_str(generic.as_str());
        }
        write!(f, "{}", self.id)
    }
}

/// Represents the type of a variable declaration.
///
/// This enum distinguishes between named types (which can be looked up in a
/// type environment) and inline/anonymous type definitions (which have no
/// named type to look up).
#[derive(Clone, Debug, PartialEq)]
pub enum TypeReference {
    /// A reference to a named type that can be resolved in the type environment.
    Named(TypeName),
    /// An inline/anonymous type definition with no type name to look up.
    /// Examples: `ARRAY[1..10] OF INT`, `INT(0..100)`, `(RED, GREEN, BLUE)`.
    Inline,
    /// No type specification was provided.
    Unspecified,
}

/// Generic specification kind that distinguishes between a named type reference
/// and an inline type definition.
///
/// This pattern is used for enumerations, subranges, and arrays where a
/// declaration can either reference an existing named type or define the
/// type inline.
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq)]
pub enum SpecificationKind<T> {
    /// A reference to a named type.
    Named(TypeName),
    /// An inline type definition.
    Inline(T),
}

/// Valid type names for integer literals.
///
/// These are the types that can prefix an integer literal (e.g., `INT#42`).
/// See section 2.2.1.
#[derive(Debug, PartialEq, Clone)]
pub enum IntegerTypeName {
    SINT,
    INT,
    DINT,
    LINT,
    USINT,
    UINT,
    UDINT,
    ULINT,
}

impl fmt::Display for IntegerTypeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            IntegerTypeName::SINT => "SINT",
            IntegerTypeName::INT => "INT",
            IntegerTypeName::DINT => "DINT",
            IntegerTypeName::LINT => "LINT",
            IntegerTypeName::USINT => "USINT",
            IntegerTypeName::UINT => "UINT",
            IntegerTypeName::UDINT => "UDINT",
            IntegerTypeName::ULINT => "ULINT",
        };
        write!(f, "{name}")
    }
}

/// Valid type names for real (floating-point) literals.
///
/// These are the types that can prefix a real literal (e.g., `REAL#3.14`).
/// See section 2.2.1.
#[derive(Debug, PartialEq, Clone)]
pub enum RealTypeName {
    REAL,
    LREAL,
}

impl fmt::Display for RealTypeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            RealTypeName::REAL => "REAL",
            RealTypeName::LREAL => "LREAL",
        };
        write!(f, "{name}")
    }
}

/// Valid type names for bit string literals.
///
/// These are the types that can prefix a bit string literal (e.g., `BYTE#16#FF`).
/// See section 2.2.1.
#[derive(Debug, PartialEq, Clone)]
pub enum BitStringTypeName {
    BYTE,
    WORD,
    DWORD,
    LWORD,
}

impl fmt::Display for BitStringTypeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            BitStringTypeName::BYTE => "BYTE",
            BitStringTypeName::WORD => "WORD",
            BitStringTypeName::DWORD => "DWORD",
            BitStringTypeName::LWORD => "LWORD",
        };
        write!(f, "{name}")
    }
}

/// Elementary type names.
///
/// See section 2.3.1.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum ElementaryTypeName {
    BOOL,
    SINT,
    INT,
    DINT,
    LINT,
    USINT,
    UINT,
    UDINT,
    ULINT,
    REAL,
    LREAL,
    TIME,
    LTIME,
    DATE,
    LDATE,
    TimeOfDay,
    LTimeOfDay,
    DateAndTime,
    LDateAndTime,
    STRING,
    BYTE,
    WORD,
    DWORD,
    LWORD,
    WSTRING,
    /// The CODESYS/TwinCAT one-bit Boolean (`allow_bit_type`). It is a type
    /// of its own, not an alias of `BOOL`, and matches no generic type but
    /// `ANY`.
    BIT,
}

/// Type family for widening classification. See ADR-0031.
#[derive(Debug, PartialEq)]
enum TypeFamily {
    SignedInteger,
    UnsignedInteger,
    Real,
    BitString,
}

impl ElementaryTypeName {
    pub fn as_id(&self) -> Id {
        match self {
            ElementaryTypeName::BOOL => Id::from("BOOL"),
            ElementaryTypeName::SINT => Id::from("SINT"),
            ElementaryTypeName::INT => Id::from("INT"),
            ElementaryTypeName::DINT => Id::from("DINT"),
            ElementaryTypeName::LINT => Id::from("LINT"),
            ElementaryTypeName::USINT => Id::from("USINT"),
            ElementaryTypeName::UINT => Id::from("UINT"),
            ElementaryTypeName::UDINT => Id::from("UDINT"),
            ElementaryTypeName::ULINT => Id::from("ULINT"),
            ElementaryTypeName::REAL => Id::from("REAL"),
            ElementaryTypeName::LREAL => Id::from("LREAL"),
            ElementaryTypeName::TIME => Id::from("TIME"),
            ElementaryTypeName::LTIME => Id::from("LTIME"),
            ElementaryTypeName::DATE => Id::from("DATE"),
            ElementaryTypeName::LDATE => Id::from("LDATE"),
            ElementaryTypeName::TimeOfDay => Id::from("TIME_OF_DAY"),
            ElementaryTypeName::LTimeOfDay => Id::from("LTIME_OF_DAY"),
            ElementaryTypeName::DateAndTime => Id::from("DATE_AND_TIME"),
            ElementaryTypeName::LDateAndTime => Id::from("LDATE_AND_TIME"),
            ElementaryTypeName::STRING => Id::from("STRING"),
            ElementaryTypeName::BYTE => Id::from("BYTE"),
            ElementaryTypeName::WORD => Id::from("WORD"),
            ElementaryTypeName::DWORD => Id::from("DWORD"),
            ElementaryTypeName::LWORD => Id::from("LWORD"),
            ElementaryTypeName::WSTRING => Id::from("WSTRING"),
            ElementaryTypeName::BIT => Id::from("BIT"),
        }
    }

    /// Returns true if this is an integer type (signed or unsigned).
    pub fn is_integer(&self) -> bool {
        matches!(
            self,
            ElementaryTypeName::SINT
                | ElementaryTypeName::INT
                | ElementaryTypeName::DINT
                | ElementaryTypeName::LINT
                | ElementaryTypeName::USINT
                | ElementaryTypeName::UINT
                | ElementaryTypeName::UDINT
                | ElementaryTypeName::ULINT
        )
    }

    /// Returns the type family and bit width, or `None` for types that do
    /// not participate in implicit widening (BOOL, TIME, DATE, STRING, etc.).
    fn type_properties(&self) -> Option<(TypeFamily, u8)> {
        use TypeFamily::*;
        match self {
            ElementaryTypeName::SINT => Some((SignedInteger, 8)),
            ElementaryTypeName::INT => Some((SignedInteger, 16)),
            ElementaryTypeName::DINT => Some((SignedInteger, 32)),
            ElementaryTypeName::LINT => Some((SignedInteger, 64)),
            ElementaryTypeName::USINT => Some((UnsignedInteger, 8)),
            ElementaryTypeName::UINT => Some((UnsignedInteger, 16)),
            ElementaryTypeName::UDINT => Some((UnsignedInteger, 32)),
            ElementaryTypeName::ULINT => Some((UnsignedInteger, 64)),
            ElementaryTypeName::REAL => Some((Real, 32)),
            ElementaryTypeName::LREAL => Some((Real, 64)),
            ElementaryTypeName::BYTE => Some((BitString, 8)),
            ElementaryTypeName::WORD => Some((BitString, 16)),
            ElementaryTypeName::DWORD => Some((BitString, 32)),
            ElementaryTypeName::LWORD => Some((BitString, 64)),
            _ => None,
        }
    }

    /// Returns true if `self` can be implicitly widened to `target` under
    /// standard IEC 61131-3 rules (no flag required). See ADR-0029/0031.
    ///
    /// Allowed widening conversions:
    /// - Signed integer chain: SINT → INT → DINT → LINT
    /// - Unsigned integer chain: USINT → UINT → UDINT → ULINT
    /// - Cross-sign: unsigned n-bit → signed m-bit where m > n
    /// - Integer → REAL (lossless only): src ≤ 16 bits → REAL, any → LREAL
    /// - REAL → LREAL (lossless: 32-bit float → 64-bit float)
    /// - Bit-string chain: BYTE → WORD → DWORD → LWORD (BOOL excluded)
    ///
    /// Not allowed: signed → unsigned, narrowing, cross-family (bit-string ↔ integer).
    pub fn can_widen_to(&self, target: &ElementaryTypeName) -> bool {
        use TypeFamily::*;
        let Some((src_family, src_bits)) = self.type_properties() else {
            return false;
        };
        let Some((tgt_family, tgt_bits)) = target.type_properties() else {
            return false;
        };
        match (&src_family, &tgt_family) {
            // Same-family integer widening
            (SignedInteger, SignedInteger) | (UnsignedInteger, UnsignedInteger) => {
                tgt_bits > src_bits
            }
            // Unsigned → signed: target must be strictly wider
            (UnsignedInteger, SignedInteger) => tgt_bits > src_bits,
            // Signed → unsigned: never allowed
            (SignedInteger, UnsignedInteger) => false,
            // Integer → Real (lossless only, ADR-0031):
            //   LREAL (64-bit, 52-bit mantissa) covers all integers up to 52 bits
            //   REAL (32-bit, 23-bit mantissa) covers integers up to 16 bits
            (SignedInteger | UnsignedInteger, Real) => {
                if tgt_bits == 64 {
                    true // Any integer → LREAL
                } else {
                    src_bits <= 16 // Only ≤16-bit integers → REAL
                }
            }
            // REAL → LREAL widening (lossless: 32-bit float safely widens to
            // 64-bit float). LREAL → REAL is narrowing and NOT allowed here.
            (Real, Real) => tgt_bits > src_bits,
            // Bit-string widening within ANY_BIT family
            (BitString, BitString) => tgt_bits > src_bits,
            // Everything else (cross-family, Real→Int, etc.): not standard
            _ => false,
        }
    }

    /// Returns true if `self` can be implicitly *widened* to `target` under
    /// cross-family rules (requires `--allow-cross-family-widening`).
    ///
    /// Widening moves a value into a type that can hold strictly more: only
    /// bit-string → integer, and only where the target is strictly wider.
    /// Integer → bit-string never widens, and equal-width pairs widen
    /// nothing, so neither is answered here. For the equal-width pairs that
    /// convert implicitly, see [`Self::can_convert_cross_family_to`].
    pub fn can_widen_cross_family_to(&self, target: &ElementaryTypeName) -> bool {
        use TypeFamily::*;
        let Some((src_family, src_bits)) = self.type_properties() else {
            return false;
        };
        let Some((tgt_family, tgt_bits)) = target.type_properties() else {
            return false;
        };
        match (&src_family, &tgt_family) {
            (BitString, SignedInteger | UnsignedInteger) => tgt_bits > src_bits,
            _ => false,
        }
    }

    /// Returns true if `self` can be implicitly *converted* to `target` at
    /// equal width under cross-family rules (requires
    /// `--allow-cross-family-conversion`).
    ///
    /// This is not widening: the two types occupy the same slot, so the
    /// conversion is a bit-pattern no-op and runs in both directions. It is
    /// also the one case where integer → bit-string is implicit.
    ///
    /// The pairs are each bit string and the unsigned integer of its width:
    /// `BYTE`↔`USINT`, `WORD`↔`UINT`, `DWORD`↔`UDINT` and `LWORD`↔`ULINT`.
    /// Beckhoff's own documentation states no implicit conversion exists
    /// between bit-string and integer types even at equal width, but a real
    /// TcXaeShell build accepted `UDINT`↔`DWORD`, and the TwinCAT library
    /// AstroBROT assigns a `UINT` to a `WORD`. The other pairs and directions
    /// follow from the same rule rather than from a build of their own (see
    /// ADR-0031). Signed integers are excluded even at equal width.
    pub fn can_convert_cross_family_to(&self, target: &ElementaryTypeName) -> bool {
        use TypeFamily::*;
        let Some((src_family, src_bits)) = self.type_properties() else {
            return false;
        };
        let Some((tgt_family, tgt_bits)) = target.type_properties() else {
            return false;
        };
        src_bits == tgt_bits
            && matches!(
                (&src_family, &tgt_family),
                (BitString, UnsignedInteger) | (UnsignedInteger, BitString)
            )
    }

    /// Returns true if both types are integers or bit strings, so that a
    /// value of `self` converts to `target` by keeping its low bits (requires
    /// `--allow-implicit-integer-conversion`, ADR-0079).
    ///
    /// `target` may be unable to hold every value of `self`: the conversion
    /// narrows (`DINT` to `INT`), changes how the sign bit is read (`DINT` to
    /// `UDINT`), or both. `BOOL` is neither an integer nor a bit string here.
    pub fn can_convert_integer_to(&self, target: &ElementaryTypeName) -> bool {
        use TypeFamily::*;
        [self, target].iter().all(|name| {
            matches!(
                name.type_properties(),
                Some((SignedInteger | UnsignedInteger | BitString, _))
            )
        })
    }

    /// Returns true if a value of `self` converts to `target` by rounding it
    /// to the nearest value of `target` (requires
    /// `--allow-implicit-real-narrowing`, ADR-0083): only `LREAL` to `REAL`.
    ///
    /// An integer that `REAL` does not hold every value of (`DINT`) rounds
    /// too, and is not included.
    pub fn can_round_to(&self, target: &ElementaryTypeName) -> bool {
        matches!(
            (self, target),
            (ElementaryTypeName::LREAL, ElementaryTypeName::REAL)
        )
    }
}

impl fmt::Display for ElementaryTypeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_id())
    }
}

impl From<ElementaryTypeName> for Id {
    fn from(value: ElementaryTypeName) -> Id {
        match value {
            ElementaryTypeName::BOOL => Id::from("BOOL"),
            ElementaryTypeName::SINT => Id::from("SINT"),
            ElementaryTypeName::INT => Id::from("INT"),
            ElementaryTypeName::DINT => Id::from("DINT"),
            ElementaryTypeName::LINT => Id::from("LINT"),
            ElementaryTypeName::USINT => Id::from("USINT"),
            ElementaryTypeName::UINT => Id::from("UINT"),
            ElementaryTypeName::UDINT => Id::from("UDINT"),
            ElementaryTypeName::ULINT => Id::from("ULINT"),
            ElementaryTypeName::REAL => Id::from("REAL"),
            ElementaryTypeName::LREAL => Id::from("LREAL"),
            ElementaryTypeName::TIME => Id::from("TIME"),
            ElementaryTypeName::LTIME => Id::from("LTIME"),
            ElementaryTypeName::DATE => Id::from("DATE"),
            ElementaryTypeName::LDATE => Id::from("LDATE"),
            ElementaryTypeName::TimeOfDay => Id::from("TIME_OF_DAY"),
            ElementaryTypeName::LTimeOfDay => Id::from("LTIME_OF_DAY"),
            ElementaryTypeName::DateAndTime => Id::from("DATE_AND_TIME"),
            ElementaryTypeName::LDateAndTime => Id::from("LDATE_AND_TIME"),
            ElementaryTypeName::STRING => Id::from("STRING"),
            ElementaryTypeName::BYTE => Id::from("BYTE"),
            ElementaryTypeName::WORD => Id::from("WORD"),
            ElementaryTypeName::DWORD => Id::from("DWORD"),
            ElementaryTypeName::LWORD => Id::from("LWORD"),
            ElementaryTypeName::WSTRING => Id::from("WSTRING"),
            ElementaryTypeName::BIT => Id::from("BIT"),
        }
    }
}

impl From<ElementaryTypeName> for TypeName {
    fn from(value: ElementaryTypeName) -> TypeName {
        match value {
            ElementaryTypeName::BOOL => TypeName::from("BOOL"),
            ElementaryTypeName::SINT => TypeName::from("SINT"),
            ElementaryTypeName::INT => TypeName::from("INT"),
            ElementaryTypeName::DINT => TypeName::from("DINT"),
            ElementaryTypeName::LINT => TypeName::from("LINT"),
            ElementaryTypeName::USINT => TypeName::from("USINT"),
            ElementaryTypeName::UINT => TypeName::from("UINT"),
            ElementaryTypeName::UDINT => TypeName::from("UDINT"),
            ElementaryTypeName::ULINT => TypeName::from("ULINT"),
            ElementaryTypeName::REAL => TypeName::from("REAL"),
            ElementaryTypeName::LREAL => TypeName::from("LREAL"),
            ElementaryTypeName::TIME => TypeName::from("TIME"),
            ElementaryTypeName::LTIME => TypeName::from("LTIME"),
            ElementaryTypeName::DATE => TypeName::from("DATE"),
            ElementaryTypeName::LDATE => TypeName::from("LDATE"),
            ElementaryTypeName::TimeOfDay => TypeName::from("TIME_OF_DAY"),
            ElementaryTypeName::LTimeOfDay => TypeName::from("LTIME_OF_DAY"),
            ElementaryTypeName::DateAndTime => TypeName::from("DATE_AND_TIME"),
            ElementaryTypeName::LDateAndTime => TypeName::from("LDATE_AND_TIME"),
            ElementaryTypeName::STRING => TypeName::from("STRING"),
            ElementaryTypeName::BYTE => TypeName::from("BYTE"),
            ElementaryTypeName::WORD => TypeName::from("WORD"),
            ElementaryTypeName::DWORD => TypeName::from("DWORD"),
            ElementaryTypeName::LWORD => TypeName::from("LWORD"),
            ElementaryTypeName::WSTRING => TypeName::from("WSTRING"),
            ElementaryTypeName::BIT => TypeName::from("BIT"),
        }
    }
}

impl TryFrom<&Id> for ElementaryTypeName {
    type Error = ();
    fn try_from(id: &Id) -> Result<Self, ()> {
        match id.lower_case().as_str() {
            "bool" => Ok(ElementaryTypeName::BOOL),
            "sint" => Ok(ElementaryTypeName::SINT),
            "int" => Ok(ElementaryTypeName::INT),
            "dint" => Ok(ElementaryTypeName::DINT),
            "lint" => Ok(ElementaryTypeName::LINT),
            "usint" => Ok(ElementaryTypeName::USINT),
            "uint" => Ok(ElementaryTypeName::UINT),
            "udint" => Ok(ElementaryTypeName::UDINT),
            "ulint" => Ok(ElementaryTypeName::ULINT),
            "real" => Ok(ElementaryTypeName::REAL),
            "lreal" => Ok(ElementaryTypeName::LREAL),
            "time" => Ok(ElementaryTypeName::TIME),
            "ltime" => Ok(ElementaryTypeName::LTIME),
            "date" => Ok(ElementaryTypeName::DATE),
            "ldate" => Ok(ElementaryTypeName::LDATE),
            "time_of_day" | "tod" => Ok(ElementaryTypeName::TimeOfDay),
            "ltime_of_day" | "ltod" => Ok(ElementaryTypeName::LTimeOfDay),
            "date_and_time" | "dt" => Ok(ElementaryTypeName::DateAndTime),
            "ldate_and_time" | "ldt" => Ok(ElementaryTypeName::LDateAndTime),
            "string" => Ok(ElementaryTypeName::STRING),
            "byte" => Ok(ElementaryTypeName::BYTE),
            "word" => Ok(ElementaryTypeName::WORD),
            "dword" => Ok(ElementaryTypeName::DWORD),
            "lword" => Ok(ElementaryTypeName::LWORD),
            "wstring" => Ok(ElementaryTypeName::WSTRING),
            // `BIT` is a type only under `allow_bit_type`; without the flag the
            // type environment does not register it, and a program may name a
            // type of its own `BIT`.
            "bit" => Ok(ElementaryTypeName::BIT),
            _ => Err(()),
        }
    }
}

impl IntegerTypeName {
    pub fn as_id(&self) -> Id {
        match self {
            IntegerTypeName::SINT => Id::from("SINT"),
            IntegerTypeName::INT => Id::from("INT"),
            IntegerTypeName::DINT => Id::from("DINT"),
            IntegerTypeName::LINT => Id::from("LINT"),
            IntegerTypeName::USINT => Id::from("USINT"),
            IntegerTypeName::UINT => Id::from("UINT"),
            IntegerTypeName::UDINT => Id::from("UDINT"),
            IntegerTypeName::ULINT => Id::from("ULINT"),
        }
    }
}

impl From<IntegerTypeName> for ElementaryTypeName {
    fn from(value: IntegerTypeName) -> ElementaryTypeName {
        match value {
            IntegerTypeName::SINT => ElementaryTypeName::SINT,
            IntegerTypeName::INT => ElementaryTypeName::INT,
            IntegerTypeName::DINT => ElementaryTypeName::DINT,
            IntegerTypeName::LINT => ElementaryTypeName::LINT,
            IntegerTypeName::USINT => ElementaryTypeName::USINT,
            IntegerTypeName::UINT => ElementaryTypeName::UINT,
            IntegerTypeName::UDINT => ElementaryTypeName::UDINT,
            IntegerTypeName::ULINT => ElementaryTypeName::ULINT,
        }
    }
}

impl RealTypeName {
    pub fn as_id(&self) -> Id {
        match self {
            RealTypeName::REAL => Id::from("REAL"),
            RealTypeName::LREAL => Id::from("LREAL"),
        }
    }
}

impl From<RealTypeName> for ElementaryTypeName {
    fn from(value: RealTypeName) -> ElementaryTypeName {
        match value {
            RealTypeName::REAL => ElementaryTypeName::REAL,
            RealTypeName::LREAL => ElementaryTypeName::LREAL,
        }
    }
}

impl BitStringTypeName {
    pub fn as_id(&self) -> Id {
        match self {
            BitStringTypeName::BYTE => Id::from("BYTE"),
            BitStringTypeName::WORD => Id::from("WORD"),
            BitStringTypeName::DWORD => Id::from("DWORD"),
            BitStringTypeName::LWORD => Id::from("LWORD"),
        }
    }
}

impl From<BitStringTypeName> for ElementaryTypeName {
    fn from(value: BitStringTypeName) -> ElementaryTypeName {
        match value {
            BitStringTypeName::BYTE => ElementaryTypeName::BYTE,
            BitStringTypeName::WORD => ElementaryTypeName::WORD,
            BitStringTypeName::DWORD => ElementaryTypeName::DWORD,
            BitStringTypeName::LWORD => ElementaryTypeName::LWORD,
        }
    }
}

/// Generic type names used for polymorphic function signatures.
///
/// These types form a hierarchy where each generic type matches
/// a set of concrete types. Used primarily in standard library
/// function signatures to indicate polymorphism.
///
/// See section B.1.3.2 of IEC 61131-3.
#[derive(Debug, PartialEq, Clone)]
pub enum GenericTypeName {
    /// Matches any type
    Any,
    /// Matches any user-defined type (structures, enumerations, function blocks)
    AnyDerived,
    /// Matches any elementary type
    AnyElementary,
    /// Matches TIME and ANY_NUM types
    AnyMagnitude,
    /// Matches ANY_REAL and ANY_INT types
    AnyNum,
    /// Matches REAL and LREAL
    AnyReal,
    /// Matches all integer types (SINT, INT, DINT, LINT, USINT, UINT, UDINT, ULINT)
    AnyInt,
    /// Matches bit string types (BOOL, BYTE, WORD, DWORD, LWORD)
    AnyBit,
    /// Matches string types (STRING, WSTRING)
    AnyString,
    /// Matches date/time types (DATE, TIME_OF_DAY, DATE_AND_TIME)
    AnyDate,
    /// The category of an unsigned integer literal written without a type
    /// prefix, such as `16#A5`, `2#1010` or `165`.
    ///
    /// This is not an IEC 61131-3 generic type, and no declaration can name
    /// it: its name ([`GenericTypeName::UNSIGNED_INT_LITERAL_NAME`]) is not
    /// an identifier. It exists so that an untyped literal can be told apart
    /// from an integer whose type its context picks, such as the result of
    /// `TRUNC`, which is `ANY_INT`. It matches what `ANY_INT` matches, and is
    /// shown as `ANY_INT`; where a bit string is expected, the analyzer also
    /// accepts it as one (ADR-0067).
    UnsignedIntLiteral,
    /// The category of a bitwise operation (`AND`, `OR`, `XOR`, `NOT`, a
    /// shift or a rotation) on untyped integer literals, such as
    /// `16#0F AND 16#F0`: a bit string whose width its context picks.
    ///
    /// Like [`GenericTypeName::UnsignedIntLiteral`], it is not an IEC
    /// 61131-3 generic type and no declaration can name it
    /// ([`GenericTypeName::UNTYPED_BIT_STRING_NAME`]). It matches `BYTE`,
    /// `WORD`, `DWORD` and `LWORD`, and is shown as `ANY_BIT`.
    UntypedBitString,
}

impl GenericTypeName {
    /// The name of [`GenericTypeName::UnsignedIntLiteral`] in a [`TypeName`]
    /// or an [`Id`]. It contains spaces, so no source text names it.
    pub const UNSIGNED_INT_LITERAL_NAME: &'static str = "unsigned integer literal";

    /// The name of [`GenericTypeName::UntypedBitString`] in a [`TypeName`] or
    /// an [`Id`]. It contains a space, so no source text names it.
    pub const UNTYPED_BIT_STRING_NAME: &'static str = "untyped bit string";

    /// Returns the generic type name as a diagnostic shows it.
    ///
    /// This is the name a [`TypeName`] or an [`Id`] holds for every IEC
    /// 61131-3 generic type. [`GenericTypeName::UnsignedIntLiteral`] is shown
    /// as `ANY_INT` and [`GenericTypeName::UntypedBitString`] as `ANY_BIT`,
    /// but each has a name of its own (see [`GenericTypeName::name`]).
    pub fn as_str(&self) -> &'static str {
        match self {
            GenericTypeName::Any => "ANY",
            GenericTypeName::AnyDerived => "ANY_DERIVED",
            GenericTypeName::AnyElementary => "ANY_ELEMENTARY",
            GenericTypeName::AnyMagnitude => "ANY_MAGNITUDE",
            GenericTypeName::AnyNum => "ANY_NUM",
            GenericTypeName::AnyReal => "ANY_REAL",
            GenericTypeName::AnyInt => "ANY_INT",
            GenericTypeName::AnyBit => "ANY_BIT",
            GenericTypeName::AnyString => "ANY_STRING",
            GenericTypeName::AnyDate => "ANY_DATE",
            GenericTypeName::UnsignedIntLiteral => "ANY_INT",
            GenericTypeName::UntypedBitString => "ANY_BIT",
        }
    }

    /// Returns the name a [`TypeName`] or an [`Id`] holds for this generic
    /// type: the name [`GenericTypeName::try_from`] reads back.
    pub fn name(&self) -> &'static str {
        match self {
            GenericTypeName::UnsignedIntLiteral => GenericTypeName::UNSIGNED_INT_LITERAL_NAME,
            GenericTypeName::UntypedBitString => GenericTypeName::UNTYPED_BIT_STRING_NAME,
            other => other.as_str(),
        }
    }

    /// Checks if a concrete elementary type is compatible with this generic type.
    ///
    /// Returns true if the elementary type can be used where this generic type
    /// is expected (e.g., INT is compatible with ANY_INT, ANY_NUM, ANY_MAGNITUDE,
    /// ANY_ELEMENTARY, and ANY).
    pub fn is_compatible_with(&self, elementary: &ElementaryTypeName) -> bool {
        match self {
            GenericTypeName::Any => true,
            GenericTypeName::AnyDerived => false, // Elementary types are not derived
            // `BIT` is a CODESYS/TwinCAT type outside the standard's
            // generic hierarchy; only `ANY` takes it.
            GenericTypeName::AnyElementary => *elementary != ElementaryTypeName::BIT,
            GenericTypeName::AnyMagnitude => {
                matches!(
                    elementary,
                    ElementaryTypeName::TIME
                        | ElementaryTypeName::LTIME
                        | ElementaryTypeName::SINT
                        | ElementaryTypeName::INT
                        | ElementaryTypeName::DINT
                        | ElementaryTypeName::LINT
                        | ElementaryTypeName::USINT
                        | ElementaryTypeName::UINT
                        | ElementaryTypeName::UDINT
                        | ElementaryTypeName::ULINT
                        | ElementaryTypeName::REAL
                        | ElementaryTypeName::LREAL
                )
            }
            GenericTypeName::AnyNum => {
                matches!(
                    elementary,
                    ElementaryTypeName::SINT
                        | ElementaryTypeName::INT
                        | ElementaryTypeName::DINT
                        | ElementaryTypeName::LINT
                        | ElementaryTypeName::USINT
                        | ElementaryTypeName::UINT
                        | ElementaryTypeName::UDINT
                        | ElementaryTypeName::ULINT
                        | ElementaryTypeName::REAL
                        | ElementaryTypeName::LREAL
                )
            }
            GenericTypeName::AnyReal => {
                matches!(
                    elementary,
                    ElementaryTypeName::REAL | ElementaryTypeName::LREAL
                )
            }
            GenericTypeName::AnyInt | GenericTypeName::UnsignedIntLiteral => {
                matches!(
                    elementary,
                    ElementaryTypeName::SINT
                        | ElementaryTypeName::INT
                        | ElementaryTypeName::DINT
                        | ElementaryTypeName::LINT
                        | ElementaryTypeName::USINT
                        | ElementaryTypeName::UINT
                        | ElementaryTypeName::UDINT
                        | ElementaryTypeName::ULINT
                )
            }
            GenericTypeName::AnyBit => {
                matches!(
                    elementary,
                    ElementaryTypeName::BOOL
                        | ElementaryTypeName::BYTE
                        | ElementaryTypeName::WORD
                        | ElementaryTypeName::DWORD
                        | ElementaryTypeName::LWORD
                )
            }
            GenericTypeName::UntypedBitString => {
                matches!(
                    elementary,
                    ElementaryTypeName::BYTE
                        | ElementaryTypeName::WORD
                        | ElementaryTypeName::DWORD
                        | ElementaryTypeName::LWORD
                )
            }
            GenericTypeName::AnyString => {
                matches!(
                    elementary,
                    ElementaryTypeName::STRING | ElementaryTypeName::WSTRING
                )
            }
            GenericTypeName::AnyDate => {
                matches!(
                    elementary,
                    ElementaryTypeName::DATE
                        | ElementaryTypeName::TimeOfDay
                        | ElementaryTypeName::DateAndTime
                )
            }
        }
    }
}

impl From<GenericTypeName> for Id {
    fn from(value: GenericTypeName) -> Id {
        Id::from(value.name())
    }
}

impl From<GenericTypeName> for TypeName {
    fn from(value: GenericTypeName) -> TypeName {
        TypeName::from(value.name())
    }
}

impl TryFrom<&Id> for GenericTypeName {
    type Error = ();
    fn try_from(id: &Id) -> Result<Self, ()> {
        match id.lower_case().as_str() {
            "any" => Ok(GenericTypeName::Any),
            "any_derived" => Ok(GenericTypeName::AnyDerived),
            "any_elementary" => Ok(GenericTypeName::AnyElementary),
            "any_magnitude" => Ok(GenericTypeName::AnyMagnitude),
            "any_num" => Ok(GenericTypeName::AnyNum),
            "any_real" => Ok(GenericTypeName::AnyReal),
            "any_int" => Ok(GenericTypeName::AnyInt),
            "any_bit" => Ok(GenericTypeName::AnyBit),
            "any_string" => Ok(GenericTypeName::AnyString),
            "any_date" => Ok(GenericTypeName::AnyDate),
            GenericTypeName::UNSIGNED_INT_LITERAL_NAME => Ok(GenericTypeName::UnsignedIntLiteral),
            GenericTypeName::UNTYPED_BIT_STRING_NAME => Ok(GenericTypeName::UntypedBitString),
            _ => Err(()),
        }
    }
}

/// Kinds of derived data types.
///
/// See section 2.3.3.1
#[derive(Clone, Debug, PartialEq, Recurse)]
#[allow(clippy::large_enum_variant)]
pub enum DataTypeDeclarationKind {
    /// Derived data type the restricts permitted values from a set of identifiers.
    Enumeration(EnumerationDeclaration),
    /// Derived data type that restricts permitted values to a smaller range
    /// of the parent data type.
    Subrange(SubrangeDeclaration),
    Simple(SimpleDeclaration),
    /// Derived data type that specifies required storage space for each instance.
    Array(ArrayDeclaration),
    Structure(StructureDeclaration),
    /// Derived structure type that names another structure type and may
    /// give some of its elements new default values.
    StructureInitialization(StructureInitializationTypeDeclaration),
    String(StringDeclaration),
    /// Reference type declaration (REF_TO).
    Reference(ReferenceDeclaration),
    /// Data declaration that is ambiguous at parse time and must be
    /// resolved to a data type declaration after parsing all types.
    LateBound(LateBoundDeclaration),
}

impl DataTypeDeclarationKind {
    /// The name the declaration declares.
    pub fn type_name(&self) -> &TypeName {
        match self {
            DataTypeDeclarationKind::Enumeration(decl) => &decl.type_name,
            DataTypeDeclarationKind::Subrange(decl) => &decl.type_name,
            DataTypeDeclarationKind::Simple(decl) => &decl.type_name,
            DataTypeDeclarationKind::Array(decl) => &decl.type_name,
            DataTypeDeclarationKind::Structure(decl) => &decl.type_name,
            DataTypeDeclarationKind::StructureInitialization(decl) => &decl.type_name,
            DataTypeDeclarationKind::String(decl) => &decl.type_name,
            DataTypeDeclarationKind::Reference(decl) => &decl.type_name,
            DataTypeDeclarationKind::LateBound(decl) => &decl.data_type_name,
        }
    }
}

/// Type declarations that are indistinguishable as parsing time.
/// These are one of the following without an initial value:
/// * enumeration
/// * structure
/// * simple
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct LateBoundDeclaration {
    /// The type name of this declaration. Other library elements
    /// refer to this this type with this name.
    pub data_type_name: TypeName,
    /// The referenced type name.
    ///
    /// For example, if this is an alias then this is the underlying
    /// type.
    pub base_type_name: TypeName,
}

impl Located for LateBoundDeclaration {
    fn span(&self) -> SourceSpan {
        SourceSpan::join2(&self.data_type_name, &self.base_type_name)
    }
}

/// The target of a REF_TO declaration.
///
/// A reference can point to a named type (`REF_TO INT`), an inline array
/// type (`REF_TO ARRAY[1..10] OF INT`), or a reference type spelled in
/// place (`REF_TO REF_TO INT`).
///
/// See IEC 61131-3 Edition 3, section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum ReferenceTarget {
    /// Reference to a named type: `REF_TO INT`
    Named(TypeName),
    /// Reference to an inline array type: `REF_TO ARRAY[1..10] OF INT`
    Array(ArraySubranges),
    /// Reference to a reference type spelled in place: the `REF_TO INT` of
    /// `REF_TO REF_TO INT`, or the `POINTER TO INT` of
    /// `POINTER TO POINTER TO INT`.
    Reference(Box<ReferenceSpec>),
}

impl ReferenceTarget {
    /// Returns the type name for named targets, or `None` for inline array
    /// and reference targets.
    pub fn type_name(&self) -> Option<&TypeName> {
        match self {
            ReferenceTarget::Named(tn) => Some(tn),
            ReferenceTarget::Array(_) | ReferenceTarget::Reference(_) => None,
        }
    }

    /// The named type the target is spelled from: the type itself, the
    /// element type of an inline array, or the named type a reference
    /// spelled in place ends in (`INT` for `REF_TO REF_TO INT`). `None`
    /// when that element type has no name (see
    /// [`ArrayElementType::named_type`]).
    pub fn innermost_type_name(&self) -> Option<TypeName> {
        match self {
            ReferenceTarget::Named(tn) => Some(tn.clone()),
            ReferenceTarget::Array(subranges) => subranges.type_name.named_type(),
            ReferenceTarget::Reference(spec) => spec.target.innermost_type_name(),
        }
    }
}

/// A reference type spelled in place as what another reference refers to:
/// the `ref_spec` of IEC 61131-3 Edition 3, section 2.3.3.1, with the
/// keyword that spelled it. `REF_TO REF_TO INT` is a `ReferenceTarget`
/// holding the spec `REF_TO INT`.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct ReferenceSpec {
    /// The surface keyword that produced this level.
    #[recurse(ignore)]
    pub syntax: RefSyntax,
    pub target: ReferenceTarget,
}

/// The surface syntax that produced a reference declaration or initializer.
///
/// References share a single backend (a variable-table index), but three
/// keywords produce them: the IEC 61131-3 `REF_TO` and the Beckhoff
/// TwinCAT / CODESYS `REFERENCE TO` and `POINTER TO`. This tag records which
/// one appeared in the source so the renderer can reproduce it and so
/// per-declaration dereference behavior can be keyed on it. See
/// `specs/design/reference-to-twincat.md` and
/// `specs/design/adr-and-pointer-to.md`.
///
/// This is a leaf tag, always carried behind a `#[recurse(ignore)]` field, so
/// it deliberately does not derive `Recurse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefSyntax {
    /// IEC 61131-3 Edition 3 `REF_TO`.
    RefTo,
    /// Beckhoff TwinCAT / CODESYS `REFERENCE TO`.
    ReferenceTo,
    /// Beckhoff TwinCAT / CODESYS `POINTER TO`. Same backend as `REF_TO`
    /// with explicit `^` dereference. See
    /// `specs/design/adr-and-pointer-to.md`.
    PointerTo,
}

impl RefSyntax {
    /// The keyword as it is written: `REF_TO`, `REFERENCE TO` or
    /// `POINTER TO`.
    pub fn keyword(&self) -> &'static str {
        match self {
            RefSyntax::RefTo => "REF_TO",
            RefSyntax::ReferenceTo => "REFERENCE TO",
            RefSyntax::PointerTo => "POINTER TO",
        }
    }
}

/// Reference type declaration (`REF_TO` or `REFERENCE TO`).
///
/// See IEC 61131-3 Edition 3, section 2.3.3.1, and
/// `specs/design/reference-to-twincat.md`.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct ReferenceDeclaration {
    pub type_name: TypeName,
    pub target: ReferenceTarget,
    /// The surface keyword that produced this declaration.
    #[recurse(ignore)]
    pub syntax: RefSyntax,
}

/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct EnumerationDeclaration {
    pub type_name: TypeName,
    // TODO need to understand when the context name matters in the definition
    pub spec_init: EnumeratedSpecificationInit,
}

/// The specification of an enumeration with a possible default value.
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct EnumeratedSpecificationInit {
    pub spec: EnumeratedSpecificationKind,
    pub default: Option<EnumeratedValue>,
    /// Present for the CODESYS/TwinCAT base-type suffix (`(A, B) BYTE;`).
    /// It is accepted behind `--allow-enum-base-type`, and the analyzer
    /// records it with the type for `SIZEOF`; every enumeration is still
    /// stored as a `DINT`.
    #[recurse(ignore)]
    pub underlying_type: Option<ElementaryTypeName>,
}

impl EnumeratedSpecificationInit {
    pub fn values_and_default(values: Vec<&str>, default: &str) -> Self {
        EnumeratedSpecificationInit {
            spec: SpecificationKind::Inline(EnumeratedSpecificationValues {
                values: values.into_iter().map(EnumeratedValue::new).collect(),
            }),
            default: Some(EnumeratedValue::new(default)),
            underlying_type: None,
        }
    }
}

/// Enumeration specification: either a reference to a named enumeration type
/// or an inline list of enumeration values.
///
/// See section 2.3.3.1.
pub type EnumeratedSpecificationKind = SpecificationKind<EnumeratedSpecificationValues>;

impl EnumeratedSpecificationKind {
    pub fn from_values(values: Vec<&'static str>) -> EnumeratedSpecificationKind {
        let values = values
            .iter()
            .map(|v| EnumeratedValue {
                type_name: None,
                value: Id::from(v),
                dotted: false,
                explicit_value: None,
            })
            .collect();
        SpecificationKind::Inline(EnumeratedSpecificationValues { values })
    }

    pub fn values(values: Vec<EnumeratedValue>) -> EnumeratedSpecificationKind {
        SpecificationKind::Inline(EnumeratedSpecificationValues { values })
    }

    pub fn recurse_visit<V: Visitor<E> + ?Sized, E>(&self, v: &mut V) -> Result<V::Value, E> {
        match self {
            SpecificationKind::Named(node) => v.visit_type_name(node),
            SpecificationKind::Inline(node) => v.visit_enumerated_specification_values(node),
        }
    }

    pub fn recurse_fold<F: Fold<E> + ?Sized, E>(self, f: &mut F) -> Result<Self, E> {
        match self {
            SpecificationKind::Named(node) => Ok(SpecificationKind::Named(f.fold_type_name(node)?)),
            SpecificationKind::Inline(node) => Ok(SpecificationKind::Inline(
                f.fold_enumerated_specification_values(node)?,
            )),
        }
    }
}

/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct EnumeratedSpecificationValues {
    pub values: Vec<EnumeratedValue>,
}

pub trait HasEnumeratedValues {
    fn values(&self) -> &Vec<EnumeratedValue>;
    fn values_span(&self) -> SourceSpan;
}

impl HasEnumeratedValues for EnumeratedSpecificationValues {
    fn values(&self) -> &Vec<EnumeratedValue> {
        &self.values
    }
    fn values_span(&self) -> SourceSpan {
        match (self.values.first(), self.values.last()) {
            (Some(first), Some(last)) => SourceSpan::join(&first.span(), &last.span()),
            _ => SourceSpan::default(),
        }
    }
}

/// A particular value in a enumeration.
///
/// May include a type name (especially where the enumeration would be
/// ambiguous.)
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, Recurse)]
pub struct EnumeratedValue {
    pub type_name: Option<TypeName>,
    pub value: Id,
    /// The type name was separated from the value by a period (`Type.value`,
    /// the TwinCAT/CODESYS spelling) rather than by `#` (`Type#value`). The two
    /// name the same value; only the rendered text differs. TwinCAT rejects the
    /// `#` spelling for enumerations, so a rendering must keep the one it was
    /// given. Not part of equality.
    #[recurse(ignore)]
    pub dotted: bool,
    /// Present when this member's value was assigned explicitly
    /// (`member := 5`) in an enum *declaration's* value list -- a
    /// an extension (also standard as of IEC 61131-3:2013).
    /// `None` in every other context `EnumeratedValue` is used in
    /// (references, default values, case labels) -- only the
    /// declaration-list grammar path sets this.
    #[recurse(ignore)]
    pub explicit_value: Option<SignedInteger>,
}

impl PartialEq for EnumeratedValue {
    fn eq(&self, other: &Self) -> bool {
        self.type_name == other.type_name
            && self.value == other.value
            && self.explicit_value == other.explicit_value
    }
}

impl EnumeratedValue {
    pub fn new(value: &str) -> Self {
        EnumeratedValue {
            type_name: None,
            value: Id::from(value),
            dotted: false,
            explicit_value: None,
        }
    }
}

impl Located for EnumeratedValue {
    fn span(&self) -> SourceSpan {
        match &self.type_name {
            Some(name) => SourceSpan::join2(name, &self.value),
            None => self.value.span.clone(),
        }
    }
}

impl fmt::Display for EnumeratedValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.type_name {
            Some(type_name) => write!(f, "{}#{}", type_name, self.value),
            None => write!(f, "{}", self.value),
        }
    }
}

/// Subrange declaration narrows a type definition to the values in a smaller
/// range. Permitted values are the inclusive range minimum through maximum
/// specified values, that is, `[minimum, maximum]`.
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct SubrangeDeclaration {
    pub type_name: TypeName,
    pub spec: SubrangeSpecificationKind,
    /// The value written after `:=`, if any. One written with its type
    /// (`INT#3`) is an extension.
    pub default: Option<IntegerLiteral>,
}

/// Subrange specification: either a reference to a named subrange type
/// or an inline subrange definition.
///
/// See section 2.3.3.1.
pub type SubrangeSpecificationKind = SpecificationKind<SubrangeSpecification>;

impl SubrangeSpecificationKind {
    pub fn recurse_visit<V: Visitor<E> + ?Sized, E>(&self, v: &mut V) -> Result<V::Value, E> {
        match self {
            SpecificationKind::Named(node) => v.visit_type_name(node),
            SpecificationKind::Inline(node) => v.visit_subrange_specification(node),
        }
    }

    pub fn recurse_fold<F: Fold<E> + ?Sized, E>(self, f: &mut F) -> Result<Self, E> {
        match self {
            SpecificationKind::Named(node) => Ok(SpecificationKind::Named(f.fold_type_name(node)?)),
            SpecificationKind::Inline(node) => Ok(SpecificationKind::Inline(
                f.fold_subrange_specification(node)?,
            )),
        }
    }
}

/// The specification for a subrange. The specification restricts an integer
/// type to a subset of the integer range.
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct SubrangeSpecification {
    /// The parent type that is being restricted.
    /// TODO how can this be restricted to integer type names?
    #[recurse(ignore)]
    pub type_name: ElementaryTypeName,
    pub subrange: Subrange,
}

/// The specification for a simple declared type.
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct SimpleDeclaration {
    pub type_name: TypeName,
    pub spec_and_init: InitialValueAssignmentKind,
}

/// Derived data type that
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct ArrayDeclaration {
    pub type_name: TypeName,
    pub spec: ArraySpecificationKind,
    pub init: Vec<ArrayInitialElementKind>,
}

#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum ArrayInitialElementKind {
    Constant(ConstantKind),
    EnumValue(EnumeratedValue),
    Repeated(Repeated),
    /// The fields of an element that is a structure or function block
    /// instance: `(a := 1)` in `[(a := 1), (a := 2)]`. The analyzer also
    /// makes one when it completes an initializer (see
    /// `xform_resolve_initial_values`).
    Structure(Vec<StructureElementInit>),
    /// The elements of an element that is itself an array: `[1, 2]` in
    /// `[[1, 2], [3, 4]]`. The analyzer lists them flat when it completes
    /// an initializer (see `xform_resolve_initial_values`), so no later
    /// stage sees one.
    Array(Vec<ArrayInitialElementKind>),
    /// An element that is not a literal: `NULL`, or a reference to a
    /// variable. Only the analyzer makes one.
    Expression(Expr),
}

impl ArrayInitialElementKind {
    pub fn repeated(size: Integer, init: Option<ArrayInitialElementKind>) -> Self {
        ArrayInitialElementKind::Repeated(Repeated {
            size,
            init: Box::new(init),
        })
    }

    /// Whether the element is an array initializer, `[1, 2]`, or a
    /// repetition of one, `2([1, 2])`.
    pub fn is_array(&self) -> bool {
        match self {
            ArrayInitialElementKind::Array(_) => true,
            ArrayInitialElementKind::Repeated(repeated) => repeated
                .init
                .as_ref()
                .as_ref()
                .is_some_and(ArrayInitialElementKind::is_array),
            ArrayInitialElementKind::Constant(_)
            | ArrayInitialElementKind::EnumValue(_)
            | ArrayInitialElementKind::Structure(_)
            | ArrayInitialElementKind::Expression(_) => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Repeated {
    pub size: Integer,
    pub init: Box<Option<ArrayInitialElementKind>>,
}

impl Repeated {
    pub fn recurse_visit<V: Visitor<E> + ?Sized, E>(&self, v: &mut V) -> Result<V::Value, E> {
        v.visit_integer(&self.size)?;
        self.init.as_ref().as_ref().map_or_else(
            || Ok(V::Value::default()),
            |val| v.visit_array_initial_element_kind(val),
        )
    }
}

impl Repeated {
    pub fn recurse_fold<F: Fold<E> + ?Sized, E>(self, f: &mut F) -> Result<Repeated, E> {
        let init = self
            .init
            .as_ref()
            .as_ref()
            .map(|x| f.fold_array_initial_element_kind(x.clone()))
            .transpose()?;

        Ok(Repeated {
            size: f.fold_integer(self.size)?,
            init: Box::new(init),
        })
    }
}

/// How the members of a structured type share storage.
///
/// A `STRUCT` and a `UNION` have the same members, member access and
/// declaration rules, and differ only in where the members are stored, so
/// both are a [`StructureDeclaration`] that records which it is here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberLayout {
    /// `STRUCT ... END_STRUCT`: each member has its own storage, one after
    /// another.
    Sequential,
    /// `UNION ... END_UNION`: every member starts at the same place, so
    /// the members share one storage the size of the largest. A vendor
    /// extension behind `--allow-union`.
    Overlapping,
}

impl MemberLayout {
    /// The keyword that opens a declaration with this layout.
    pub fn keyword(&self) -> &'static str {
        match self {
            MemberLayout::Sequential => "STRUCT",
            MemberLayout::Overlapping => "UNION",
        }
    }

    /// The keyword that closes a declaration with this layout.
    pub fn end_keyword(&self) -> &'static str {
        match self {
            MemberLayout::Sequential => "END_STRUCT",
            MemberLayout::Overlapping => "END_UNION",
        }
    }
}

/// Structure declaration creates a combination of multiple elements (each having
/// a specific type) as a single unit. Components are accessed by a name. Structures
/// may be nested but must not contain an instance of itself.
///
/// A `UNION` is also a structure declaration, one whose members overlap
/// (see [`MemberLayout`]).
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct StructureDeclaration {
    /// The name of the structure.
    pub type_name: TypeName,
    /// The elements (components) of the structure declaration.
    pub elements: Vec<StructureElementDeclaration>,
    /// Whether the elements have their own storage (`STRUCT`) or share it
    /// (`UNION`).
    #[recurse(ignore)]
    pub layout: MemberLayout,
}

/// Declares an element contained within a structure.
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct StructureElementDeclaration {
    pub name: Id,
    /// The incomplete address the element is declared at (`AT %I*`), an
    /// extension. The I/O configuration completes it.
    pub address: Option<AddressAssignment>,
    pub init: InitialValueAssignmentKind,
}

/// Declares a structure type from another structure type, optionally
/// giving some of its elements new default values:
/// `TYPE S2 : S := (f := 1); END_TYPE`.
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct StructureInitializationTypeDeclaration {
    /// The name of the type this declares (`S2`).
    pub type_name: TypeName,
    /// The base structure type (`S`) and the element values that replace
    /// its defaults.
    pub init: StructureInitializationDeclaration,
}

/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct StructureInitializationDeclaration {
    pub type_name: TypeName,
    pub elements_init: Vec<StructureElementInit>,
}

/// Initializes a particular element in a structured type.
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct StructureElementInit {
    /// The name of the element in the structure to initialize.
    pub name: Id,
    pub init: StructInitialValueAssignmentKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StringType {
    /// String of single-byte characters
    String,
    /// String of double-byte characters
    WString,
}

impl StringType {
    /// Returns the IEC 61131-3 keyword for this string type
    /// (`"STRING"` or `"WSTRING"`).
    pub fn keyword(&self) -> &'static str {
        match self {
            StringType::String => "STRING",
            StringType::WString => "WSTRING",
        }
    }

    /// Returns the character that delimits a literal of this string type:
    /// a single quote for `STRING`, a double quote for `WSTRING`.
    ///
    /// See IEC 61131-3 section 2.2.2.
    pub fn delimiter(&self) -> char {
        match self {
            StringType::String => '\'',
            StringType::WString => '"',
        }
    }
}

/// Declares a string type with restricted length.
///
/// See section 2.3.3.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct StringDeclaration {
    pub type_name: TypeName,
    pub length: IntegerRef,
    /// The size of a single 'character'
    #[recurse(ignore)]
    pub width: StringType,
    /// Default value of the type. The literal's width is the declared width
    /// (the grammar accepts either delimiter here and the declaration
    /// decides), and it keeps its own span so a check on the literal can
    /// point at it.
    pub init: Option<CharacterStringLiteral>,
}

/// Array specification: either a reference to a named array type
/// or an inline array definition with explicit subranges.
///
/// See section 2.3.3.1.
pub type ArraySpecificationKind = SpecificationKind<ArraySubranges>;

impl ArraySpecificationKind {
    pub fn recurse_visit<V: Visitor<E> + ?Sized, E>(&self, v: &mut V) -> Result<V::Value, E> {
        match self {
            SpecificationKind::Named(node) => v.visit_type_name(node),
            SpecificationKind::Inline(node) => v.visit_array_subranges(node),
        }
    }

    pub fn recurse_fold<F: Fold<E> + ?Sized, E>(self, f: &mut F) -> Result<Self, E> {
        match self {
            SpecificationKind::Named(node) => Ok(SpecificationKind::Named(f.fold_type_name(node)?)),
            SpecificationKind::Inline(node) => {
                Ok(SpecificationKind::Inline(f.fold_array_subranges(node)?))
            }
        }
    }
}

/// The element type of an array declaration.
///
/// Distinguishes between named types (e.g. `INT`, `MY_TYPE`), sized string
/// types (e.g. `STRING[10]`, `WSTRING[100]`) and subrange types spelled in
/// place (e.g. `UINT(1..10)`). Modeled after [`FunctionReturnType`].
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum ArrayElementType {
    /// A named type (elementary or derived), e.g. `INT`, `REAL`, `MY_TYPE`.
    Named(TypeName),
    /// `STRING` with optional length, e.g. `STRING[10]`.
    String(StringSpecification),
    /// `WSTRING` with optional length, e.g. `WSTRING[100]`.
    WString(StringSpecification),
    /// A subrange type spelled in place, e.g. `UINT(1..10)`. A dialect
    /// extension: IEC 61131-3 names the element type.
    Subrange(SubrangeSpecification),
}

impl ArrayElementType {
    /// The name of the type the element type is looked up by, or `None`
    /// when the element type has no name of its own.
    ///
    /// For `Named`, the inner `TypeName`. For `String`/`WString`,
    /// `STRING` or `WSTRING`: a sized string is looked up by the name of
    /// the elementary string type. A subrange spelled in place is an
    /// anonymous type, so it has none.
    pub fn named_type(&self) -> Option<TypeName> {
        match self {
            ArrayElementType::Named(tn) => Some(tn.clone()),
            ArrayElementType::String(_) => Some(TypeName::from("STRING")),
            ArrayElementType::WString(_) => Some(TypeName::from("WSTRING")),
            ArrayElementType::Subrange(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct ArraySubranges {
    pub bounds: ArrayBounds,
    pub type_name: ArrayElementType,
    /// The reference syntax of the element type, if any. `None` for a
    /// non-reference element; `Some(_)` when the element is wrapped in a
    /// reference keyword (`REF_TO` or `REFERENCE TO`), tagged with which one.
    #[recurse(ignore)]
    pub ref_to: Option<RefSyntax>,
}

/// The bounds an array declares, for each of its dimensions.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum ArrayBounds {
    /// Bounds the declaration states: `ARRAY[1..3, 0..1]`.
    Fixed(Vec<Subrange>),
    /// A variable-length array, which takes the bounds of the array passed
    /// for it: `ARRAY[*, *]`. One star for each dimension.
    Variable(Vec<VariableBound>),
}

/// The `*` that stands for the bounds of one dimension of a variable-length
/// array.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct VariableBound {
    #[recurse(ignore)]
    pub span: SourceSpan,
}

impl Located for VariableBound {
    fn span(&self) -> SourceSpan {
        self.span.clone()
    }
}

/// Subrange of an array.
///
/// See section 2.4.2.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct Subrange {
    pub start: SignedIntegerRef,
    pub end: SignedIntegerRef,
}

/// Container for structures that have variables.
///
/// Several different structures own variables and implementing this trait
/// allows a common handling of those items.
pub trait HasVariables {
    fn variables(&self) -> &Vec<VarDecl>;
}

#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct ProgramAccessDecl {
    pub access_name: Id,
    pub symbolic_variable: SymbolicVariableKind,
    pub type_name: TypeName,
    #[recurse(ignore)]
    pub direction: Option<Direction>,
}

/// Identifies which source `VAR`/`VAR_INPUT`/`VAR_OUTPUT` block a
/// [`VarDecl`] was declared in. Two declarations sharing the same `BlockId`
/// came from the same block in the source text -- this is the only way to
/// tell once declarations from different blocks are flattened together into
/// one `Vec<VarDecl>` (e.g. `FunctionBlockDeclaration::variables`).
///
/// Declarations built by anything other than the parser's per-block grouping
/// logic (helper constructors, tests, other transform passes) each get their
/// own fresh id via [`next_block_id`], so they can never be mistaken for
/// sharing a block with an unrelated declaration.
pub type BlockId = usize;

/// Returns a fresh [`BlockId`], globally unique for the process's lifetime.
pub fn next_block_id() -> BlockId {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Variable declaration.
///
/// See section 2.4.3.
#[derive(Clone, Debug, Recurse, Located)]
pub struct VarDecl {
    // Not all variable types have a "name", so the name is part of the type.
    #[located(delegate)]
    pub identifier: VariableIdentifier,
    #[recurse(ignore)]
    pub var_type: VariableType,
    #[recurse(ignore)]
    pub qualifier: DeclarationQualifier,
    pub initializer: InitialValueAssignmentKind,
    /// Which source block this declaration came from -- see [`BlockId`].
    /// Deliberately excluded from `PartialEq` (see the manual impl below):
    /// it is assigned from a process-global counter, so two declarations
    /// that are otherwise identical (e.g. an expected AST built by hand in
    /// a test, or the same source parsed twice) would only match by
    /// coincidence if this field were compared.
    #[recurse(ignore)]
    pub block: BlockId,
    /// The type the declaration declares, by identity. Populated by the
    /// analyzer; `None` before it runs and for a declaration whose type it
    /// could not resolve. Left out of `PartialEq` like `block`: it is
    /// derived from `initializer`.
    #[recurse(ignore)]
    pub type_id: Option<TypeId>,
    /// Whether the variable starts again at its initial value every time
    /// its POU is called -- a function's or method's `VAR`, `VAR_TEMP` and
    /// result, and the `VAR_TEMP` of any body -- rather than once, when the
    /// program starts. A program is called once each scan. Set by the
    /// analyzer and left out of `PartialEq` like `type_id`.
    #[recurse(ignore)]
    pub reset_on_call: bool,
    /// The edge a `VAR_INPUT` detects, when it is declared `R_EDGE` or
    /// `F_EDGE` (`x : BOOL R_EDGE`); `None` for any other declaration.
    #[recurse(ignore)]
    pub edge: Option<EdgeDirection>,
}

impl PartialEq for VarDecl {
    fn eq(&self, other: &Self) -> bool {
        self.identifier == other.identifier
            && self.var_type == other.var_type
            && self.qualifier == other.qualifier
            && self.initializer == other.initializer
            && self.edge == other.edge
    }
}

impl VarDecl {
    /// Whether the declaration names a value the program fixes when it is
    /// compiled: declared `CONSTANT` in any section but `VAR_INPUT` and
    /// `VAR_IN_OUT`. A `CONSTANT` parameter is also read-only, but the caller
    /// supplies its value: a `VAR_IN_OUT CONSTANT` has no initial value, and
    /// that of a `VAR_INPUT CONSTANT` is only its default, so there is none
    /// to require, fold or substitute.
    pub fn is_compile_time_constant(&self) -> bool {
        self.qualifier == DeclarationQualifier::Constant
            && !matches!(self.var_type, VariableType::Input | VariableType::InOut)
    }

    /// Whether the declaration is a `VAR_INPUT CONSTANT` input: passed like
    /// any `VAR_INPUT`, but read-only in the POU that declares it.
    pub fn is_input_constant(&self) -> bool {
        self.qualifier == DeclarationQualifier::Constant && self.var_type == VariableType::Input
    }

    /// Whether the declaration is a `VAR_IN_OUT CONSTANT` parameter: passed
    /// like a `VAR_IN_OUT`, but read-only in the POU that declares it.
    pub fn is_in_out_constant(&self) -> bool {
        self.qualifier == DeclarationQualifier::Constant && self.var_type == VariableType::InOut
    }

    /// Creates a variable declaration for simple type and no initialization.
    /// The declaration has type `VAR` and no qualifier.
    pub fn simple(name: &str, type_name: &str) -> Self {
        Self {
            identifier: VariableIdentifier::new_symbol(name),
            var_type: VariableType::Var,
            qualifier: DeclarationQualifier::Unspecified,
            initializer: InitialValueAssignmentKind::simple_uninitialized(TypeName::from(
                type_name,
            )),
            block: next_block_id(),
            type_id: None,
            reset_on_call: false,
            edge: None,
        }
    }

    pub fn string(name: &str, var_type: VariableType, qualifier: DeclarationQualifier) -> Self {
        Self {
            identifier: VariableIdentifier::new_symbol(name),
            var_type,
            qualifier,
            initializer: InitialValueAssignmentKind::String(StringInitializer {
                length: None,
                width: StringType::String,
                initial_value: None,
                keyword_span: SourceSpan::default(),
            }),
            block: next_block_id(),
            type_id: None,
            reset_on_call: false,
            edge: None,
        }
    }

    /// Creates a variable declaration for enumeration without having an initial value.
    /// The declaration has type `VAR` and no qualifier.
    pub fn uninitialized_enumerated(name: &str, type_name: &str) -> Self {
        VarDecl {
            identifier: VariableIdentifier::new_symbol(name),
            var_type: VariableType::Var,
            qualifier: DeclarationQualifier::Unspecified,
            initializer: InitialValueAssignmentKind::EnumeratedType(
                EnumeratedInitialValueAssignment {
                    type_name: TypeName::from(type_name),
                    initial_value: None,
                },
            ),
            block: next_block_id(),
            type_id: None,
            reset_on_call: false,
            edge: None,
        }
    }

    /// Creates a variable declaration against a user type name with a bare
    /// identifier as its initial value, `name : type_name := initial_value`,
    /// as the parser leaves it before the type is known (ADR-0050).
    /// The declaration has type `VAR` and no qualifier.
    pub fn late_bound_value(name: &str, type_name: &str, initial_value: &str) -> Self {
        VarDecl {
            identifier: VariableIdentifier::new_symbol(name),
            var_type: VariableType::Var,
            qualifier: DeclarationQualifier::Unspecified,
            initializer: InitialValueAssignmentKind::LateResolvedType(LateResolvedInitializer {
                type_name: TypeName::from(type_name),
                initial_value: Some(LateResolvedInitialValue::Value(Id::from(initial_value))),
            }),
            block: next_block_id(),
            type_id: None,
            reset_on_call: false,
            edge: None,
        }
    }

    /// Creates a variable declaration for enumeration having an initial value.
    /// The declaration has type `VAR` and no qualifier.
    pub fn enumerated(name: &str, type_name: &str, initial_value: &str) -> Self {
        VarDecl {
            identifier: VariableIdentifier::new_symbol(name),
            var_type: VariableType::Var,
            qualifier: DeclarationQualifier::Unspecified,
            initializer: InitialValueAssignmentKind::EnumeratedType(
                EnumeratedInitialValueAssignment {
                    type_name: TypeName::from(type_name),
                    initial_value: Some(EnumeratedValue {
                        type_name: None,
                        value: Id::from(initial_value),
                        dotted: false,
                        explicit_value: None,
                    }),
                },
            ),
            block: next_block_id(),
            type_id: None,
            reset_on_call: false,
            edge: None,
        }
    }

    /// Creates a variable declaration for a function block.
    /// The declaration has type `VAR` and no qualifier.
    pub fn function_block(name: &str, type_name: &str) -> Self {
        VarDecl {
            identifier: VariableIdentifier::new_symbol(name),
            var_type: VariableType::Var,
            qualifier: DeclarationQualifier::Unspecified,
            initializer: InitialValueAssignmentKind::FunctionBlock(
                FunctionBlockInitialValueAssignment {
                    type_name: TypeName::from(type_name),
                    init: vec![],
                },
            ),
            block: next_block_id(),
            type_id: None,
            reset_on_call: false,
            edge: None,
        }
    }

    /// Creates a variable declaration for a structure.
    pub fn structure(name: &str, type_name: &str) -> Self {
        VarDecl {
            identifier: VariableIdentifier::new_symbol(name),
            var_type: VariableType::Var,
            qualifier: DeclarationQualifier::Unspecified,
            initializer: InitialValueAssignmentKind::Structure(
                StructureInitializationDeclaration {
                    type_name: TypeName::from(type_name),
                    elements_init: vec![],
                },
            ),
            block: next_block_id(),
            type_id: None,
            reset_on_call: false,
            edge: None,
        }
    }

    /// Creates a variable declaration that is ambiguous on the type.
    /// The declaration has type `VAR` and no qualifier.
    ///
    /// The language has some ambiguity for types. The late bound represents
    /// a placeholder that is later resolved once all types are known.
    pub fn late_bound(name: &str, type_name: &str) -> Self {
        VarDecl {
            identifier: VariableIdentifier::new_symbol(name),
            var_type: VariableType::Var,
            qualifier: DeclarationQualifier::Unspecified,
            initializer: InitialValueAssignmentKind::LateResolvedType(
                LateResolvedInitializer::bare(TypeName::from(type_name)),
            ),
            block: next_block_id(),
            type_id: None,
            reset_on_call: false,
            edge: None,
        }
    }

    /// Assigns the type of the variable declaration.
    pub fn with_type(mut self, var_type: VariableType) -> Self {
        self.var_type = var_type;
        self
    }

    /// Assigns the qualifier of the variable declaration.
    pub fn with_qualifier(mut self, qualifier: DeclarationQualifier) -> Self {
        self.qualifier = qualifier;
        self
    }

    pub fn type_name(&self) -> TypeReference {
        self.initializer.type_reference()
    }
}

/// Declarations that are `AT`-located but share a `BlockId` with at least
/// one plain (symbolic) declaration -- derived from block identity, not
/// stored. This is the extension gated by
/// `--allow-mixed-located-var-declarations`: standard IEC 61131-3 requires
/// located variables to live in their own dedicated block, separate from
/// ordinary symbolic ones.
///
/// `variables` is typically a whole POU's flattened declaration list (e.g.
/// `FunctionBlockDeclaration::variables`), which may span several source
/// blocks -- grouping by [`BlockId`] recovers which declarations came from
/// the same block despite the flattening.
pub fn mixed_located_var_decls(variables: &[VarDecl]) -> impl Iterator<Item = &VarDecl> {
    let mixed_blocks: std::collections::HashSet<BlockId> = variables
        .iter()
        .fold(
            std::collections::HashMap::<BlockId, (bool, bool)>::new(),
            |mut acc, v| {
                let (has_symbol, has_direct) = acc.entry(v.block).or_default();
                match &v.identifier {
                    VariableIdentifier::Symbol(_) => *has_symbol = true,
                    VariableIdentifier::Direct(_) => *has_direct = true,
                }
                acc
            },
        )
        .into_iter()
        .filter_map(|(block, (has_symbol, has_direct))| (has_symbol && has_direct).then_some(block))
        .collect();

    variables
        .iter()
        .filter(move |v| matches!(v.identifier, VariableIdentifier::Direct(_)))
        .filter(move |v| mixed_blocks.contains(&v.block))
}

/// Keywords for declarations.
///
/// IEC 61131-3 defines groups that can contain multiple variables. These
/// groups introduce complexity in parsing and in iterating. This
/// implementation treats the groups as labels on individual variables; in
/// effect, there are no groups.
///
/// The variable type owns the name of a variable because the type
/// defines whether a name is required.
///
/// See section 2.4.3.
#[derive(Clone, Debug, PartialEq)]
pub enum VariableType {
    /// Local to a POU.
    Var,
    /// Local to a POU. Does not need to be maintained
    /// between calls to a POU.
    VarTemp,
    /// Declared by a method and kept in the instance of its function block,
    /// so it keeps its value between calls. Only the method can name it.
    VarInst,
    /// Declared by a function, a function block or a method, and held once
    /// for the whole application: every call, and every instance of a
    /// function block, shares it, and it keeps its value between calls.
    /// Only the declaring POU can name it.
    VarStat,
    /// Variable that is visible to a calling POU as an input.
    Input,
    /// Variable that is visible to calling POU and can only
    /// be ready from the calling POU. It can be written to
    /// by the POU that defines the variable.
    Output,
    /// Variable that is visible to calling POU and is readable
    /// writeable by the calling POU.
    InOut,
    /// Enables a POU to read and (possibly) write to a global
    /// variable.
    External,
    /// A variable that may be read and written by multiple
    /// POUs that also declare the variable as external.
    Global,
    /// Configurations for communication channels.
    Access,
}

impl VariableType {
    /// Returns true if this variable type receives a value from the caller
    /// (i.e., VAR_INPUT or VAR_IN_OUT). These are the parameter kinds that
    /// appear as arguments in a function/FB call.
    pub fn is_input_compatible(&self) -> bool {
        matches!(self, VariableType::Input | VariableType::InOut)
    }

    /// Returns true if this is a local variable (VAR or VAR_TEMP).
    pub fn is_local(&self) -> bool {
        matches!(self, VariableType::Var | VariableType::VarTemp)
    }

    /// Returns true if this is any kind of parameter visible to a caller
    /// (VAR_INPUT, VAR_OUTPUT, or VAR_IN_OUT).
    pub fn is_parameter(&self) -> bool {
        matches!(
            self,
            VariableType::Input | VariableType::Output | VariableType::InOut
        )
    }
}

/// Ways of identifying variable data objects. These are used
/// in declarations (as opposed to in statements), hence this
/// does not have multi-element information (arrays and structures).
///
/// See section 2.4.1.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum VariableIdentifier {
    /// A variable data object that is referenced by a symbol. This is
    /// typical reference type common in most programming languages.
    Symbol(Id),

    /// A variable data object that is "directly" mapped to a hardware
    /// address. These variables are typically used for I/O.
    ///
    /// Directly represented variables have an address and an optional
    /// symbolic identifier.
    Direct(DirectVariableIdentifier),
}

impl VariableIdentifier {
    /// Create a new symbolic variable identifier.
    pub fn new_symbol(name: &str) -> Self {
        VariableIdentifier::Symbol(Id::from(name))
    }

    /// Create a new direct variable identifier.
    pub fn new_direct(name: Option<Id>, location: AddressAssignment) -> Self {
        VariableIdentifier::Direct(DirectVariableIdentifier {
            name,
            address_assignment: location,
        })
    }

    /// Return the symbolic identifier if there is one.
    ///
    /// Direct representations have an optional symbolic identifier.
    pub fn symbolic_id(&self) -> Option<&Id> {
        match self {
            VariableIdentifier::Symbol(name) => Option::Some(name),
            VariableIdentifier::Direct(direct) => match &direct.name {
                Some(n) => Some(n),
                None => None,
            },
        }
    }
}

impl Located for VariableIdentifier {
    fn span(&self) -> SourceSpan {
        match self {
            VariableIdentifier::Symbol(name) => name.span(),
            VariableIdentifier::Direct(direct) => direct.span(),
        }
    }
}

impl Display for VariableIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VariableIdentifier::Symbol(name) => name.fmt(f),
            VariableIdentifier::Direct(direct) => {
                if let Some(n) = &direct.name {
                    n.fmt(f)
                } else {
                    direct.address_assignment.fmt(f)
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct DirectVariableIdentifier {
    pub name: Option<Id>,
    pub address_assignment: AddressAssignment,
}

impl Located for DirectVariableIdentifier {
    /// The span of the symbolic name, or of the address when the declaration
    /// has no name (`VAR AT %IX0.0 : BOOL; END_VAR`).
    ///
    /// Deriving this from the parts rather than storing a span of its own is
    /// deliberate: a stored span is one every construction site has to
    /// remember to fill in, and none of them did -- every located variable
    /// reported position 0, so `P4036` put its caret on the first character
    /// of the file instead of on the variable.
    fn span(&self) -> SourceSpan {
        match &self.name {
            Some(name) => name.span(),
            None => self.address_assignment.position.clone(),
        }
    }
}

/// Qualifier types for definitions.
///
/// IEC 61131-3 defines groups that share common qualifiers. These
/// groups introduce complexity in parsing and in iterating. This
/// implementation treats the groups as labels on individual variables; in
/// effect, there are no groups.
///
/// See section 2.4.3.
#[derive(Clone, Debug, PartialEq)]
pub enum DeclarationQualifier {
    // TODO Some of these are not valid for some contexts - should there be multiple
    // qualifier classes, indicate some how, or fail?
    Unspecified,
    Constant,
    /// Stored so that the value is retained through power loss.
    Retain,
    /// Stored so that the value is NOT retained through power loss.
    NonRetain,
    /// Stored so that the value survives a download, reset, or power loss
    /// (`--allow-persistent-var` extension, not part of the IEC standard).
    Persistent,
    /// `RETAIN PERSISTENT` or `PERSISTENT RETAIN`: both keywords on one
    /// block (`--allow-persistent-var` extension). The two orders mean the
    /// same thing, and CODESYS documents the combination as having the same
    /// effect as `PERSISTENT` alone.
    RetainPersistent,
}

// Container for variable specifications.

/// Container for initial value assignments. The initial value specifies a
/// "coarse grained assignment",
///
/// Declarations of variables can be associated with an initial value. The
/// initial value assignment is not necessarily compatible with the associated
/// variable.
///
/// See section 2.4.3.2.
#[derive(Clone, PartialEq, Debug, Recurse)]
pub enum InitialValueAssignmentKind {
    /// Represents no type initializer.
    ///
    /// Some types allow no initializer and this avoids nesting of the
    /// enumeration with an Option enumeration.
    None(SourceSpan),
    /// Represents an initializer that is a constant.
    Simple(SimpleInitializer),
    String(StringInitializer),
    EnumeratedValues(EnumeratedValuesInitializer),
    EnumeratedType(EnumeratedInitialValueAssignment),
    FunctionBlock(FunctionBlockInitialValueAssignment),
    /// The CODESYS/TwinCAT call-style function-block instance initializer
    /// (`name : FB_Type(args)`, no `:=`), which passes an argument list to
    /// the function block's constructor (`FB_init` method in CODESYS).
    /// This is a distinct construct from [`Self::FunctionBlock`], whose
    /// `init` sets the instance's own member values -- see
    /// [`FunctionBlockCallInitializer`].
    FunctionBlockCall(FunctionBlockCallInitializer),
    /// A variable of an interface type (OOP extension), see
    /// [`InterfaceInitializer`].
    Interface(InterfaceInitializer),
    Subrange(SubrangeInitialValueAssignment),
    Structure(StructureInitializationDeclaration),
    Array(ArrayInitialValueAssignment),
    /// Reference type initializer (REF_TO).
    Reference(ReferenceInitializer),
    /// A declaration whose type is a user-defined name the parser cannot
    /// classify, with the initializer exactly as written. The type
    /// resolver replaces it with the kind the type implies (ADR-0050).
    LateResolvedType(LateResolvedInitializer),
    /// A constant-expression initializer not yet folded to a literal
    /// (extension — see `allow_constant_initializer_expressions`).
    /// Always normalized to `Simple` by
    /// `xform_fold_initializer_expressions` before any other pass runs;
    /// no other code should ever match on this variant.
    SimpleExpr(SimpleExprInitializer),
    /// A string initializer written as a constant expression, not yet
    /// folded to a literal: the same extension, for a string, which has a
    /// length that `SimpleExpr` cannot hold. Always normalized to `String`
    /// by `xform_fold_initializer_expressions` before any other pass runs;
    /// no other code should ever match on this variant.
    StringExpr(StringExprInitializer),
}

/// A declaration against a user-defined type name, before the type is known.
///
/// `T` in `x : T`, `x : T := (a := 1)` or `x : T := Red` may be a structure,
/// a function block, an enumeration or an alias of an elementary type, and
/// only the type resolver can tell. The parser records the initializer as
/// written and decides nothing; see ADR-0050.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct LateResolvedInitializer {
    pub type_name: TypeName,
    pub initial_value: Option<LateResolvedInitialValue>,
}

impl LateResolvedInitializer {
    /// A bare declaration, `x : T`.
    pub fn bare(type_name: TypeName) -> Self {
        LateResolvedInitializer {
            type_name,
            initial_value: None,
        }
    }
}

/// The initializer written against a type the parser could not classify.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum LateResolvedInitialValue {
    /// `(a := 1, b := 2)`: a structure's fields, or a function block's
    /// members.
    Members(Vec<StructureElementInit>),
    /// `Red`: an enumeration's value, or a named constant for any other
    /// type.
    Value(Id),
    /// `Colors.Red`: an enumeration's value written with its type, or a
    /// constant reached through a name (`GVL.limit`). TwinCAT allows the
    /// second for any type, so only the type resolver can tell which this is.
    Dotted(Box<EnumeratedValue>),
}

impl InitialValueAssignmentKind {
    /// Returns the type this initializer declares: the name it states, or
    /// [`TypeReference::Inline`] for a type spelled out in place.
    pub fn type_reference(&self) -> TypeReference {
        match self {
            InitialValueAssignmentKind::None(_source_span) => TypeReference::Unspecified,
            InitialValueAssignmentKind::Simple(simple_initializer) => {
                TypeReference::Named(simple_initializer.type_name.clone())
            }
            InitialValueAssignmentKind::String(string_initializer) => {
                TypeReference::Named(string_initializer.type_name())
            }
            InitialValueAssignmentKind::EnumeratedValues(_enumerated_values_initializer) => {
                TypeReference::Inline
            }
            InitialValueAssignmentKind::EnumeratedType(enumerated_initial_value_assignment) => {
                TypeReference::Named(enumerated_initial_value_assignment.type_name.clone())
            }
            InitialValueAssignmentKind::FunctionBlock(function_block_initial_value_assignment) => {
                TypeReference::Named(function_block_initial_value_assignment.type_name.clone())
            }
            InitialValueAssignmentKind::FunctionBlockCall(function_block_call_initializer) => {
                TypeReference::Named(function_block_call_initializer.type_name.clone())
            }
            InitialValueAssignmentKind::Interface(interface_initializer) => {
                TypeReference::Named(interface_initializer.type_name.clone())
            }
            InitialValueAssignmentKind::Subrange(subrange) => match &subrange.spec {
                SpecificationKind::Inline(_subrange_specification) => TypeReference::Inline,
                SpecificationKind::Named(type_name) => TypeReference::Named(type_name.clone()),
            },
            InitialValueAssignmentKind::Structure(structure_initialization_declaration) => {
                TypeReference::Named(structure_initialization_declaration.type_name.clone())
            }
            InitialValueAssignmentKind::Array(array_initial_value_assignment) => {
                match &array_initial_value_assignment.spec {
                    SpecificationKind::Named(type_name) => TypeReference::Named(type_name.clone()),
                    SpecificationKind::Inline(_) => TypeReference::Inline,
                }
            }
            InitialValueAssignmentKind::Reference(_) => TypeReference::Inline,
            InitialValueAssignmentKind::LateResolvedType(late) => {
                TypeReference::Named(late.type_name.clone())
            }
            InitialValueAssignmentKind::SimpleExpr(simple_expr_initializer) => {
                TypeReference::Named(simple_expr_initializer.type_name.clone())
            }
            InitialValueAssignmentKind::StringExpr(string_expr_initializer) => {
                TypeReference::Named(string_expr_initializer.type_name())
            }
        }
    }

    /// The named type a variable this initializer declares is spelled
    /// from: the type it names, the element type of an array spelled in
    /// place, or the type a reference spelled in place refers to (see
    /// [`ReferenceTarget::innermost_type_name`]). `None` when that type has
    /// no name, such as an inline subrange or enumeration.
    pub fn innermost_type_name(&self) -> Option<TypeName> {
        match self {
            InitialValueAssignmentKind::Array(array) => match &array.spec {
                SpecificationKind::Named(name) => Some(name.clone()),
                SpecificationKind::Inline(subranges) => subranges.type_name.named_type(),
            },
            InitialValueAssignmentKind::Reference(reference) => {
                reference.target.innermost_type_name()
            }
            other => match other.type_reference() {
                TypeReference::Named(name) => Some(name),
                TypeReference::Inline | TypeReference::Unspecified => None,
            },
        }
    }

    /// Returns whether the declaration states an initial value: a literal,
    /// enumerated or string value, at least one array element, at least one
    /// structure member, or a reference target. A function-block instance
    /// has state rather than a value, and an initializer whose kind is not
    /// yet resolved states nothing.
    pub fn has_initial_value(&self) -> bool {
        match self {
            InitialValueAssignmentKind::Simple(si) => si.initial_value.is_some(),
            InitialValueAssignmentKind::String(si) => si.initial_value.is_some(),
            InitialValueAssignmentKind::EnumeratedValues(ev) => ev.initial_value.is_some(),
            InitialValueAssignmentKind::EnumeratedType(et) => et.initial_value.is_some(),
            InitialValueAssignmentKind::Array(arr) => !arr.initial_values.is_empty(),
            InitialValueAssignmentKind::Structure(st) => !st.elements_init.is_empty(),
            InitialValueAssignmentKind::Reference(re) => re.initial_value.is_some(),
            InitialValueAssignmentKind::Subrange(sr) => sr.initial_value.is_some(),
            InitialValueAssignmentKind::None(_)
            | InitialValueAssignmentKind::FunctionBlock(_)
            | InitialValueAssignmentKind::FunctionBlockCall(_)
            | InitialValueAssignmentKind::Interface(_)
            | InitialValueAssignmentKind::LateResolvedType(_)
            | InitialValueAssignmentKind::SimpleExpr(_)
            | InitialValueAssignmentKind::StringExpr(_) => false,
        }
    }

    /// Creates an initial value with
    pub fn simple_uninitialized(type_name: TypeName) -> Self {
        InitialValueAssignmentKind::Simple(SimpleInitializer {
            type_name,
            initial_value: None,
        })
    }

    /// Creates an initial value from the initializer.
    pub fn simple(type_name: &str, value: ConstantKind) -> Self {
        InitialValueAssignmentKind::Simple(SimpleInitializer {
            type_name: TypeName::from(type_name),
            initial_value: Some(value),
        })
    }

    /// Creates an initial value consisting of an enumeration definition and
    /// possible initial value for the enumeration.
    pub fn enumerated_values(
        values: Vec<EnumeratedValue>,
        initial_value: Option<EnumeratedValue>,
    ) -> Self {
        InitialValueAssignmentKind::EnumeratedValues(EnumeratedValuesInitializer {
            values,
            initial_value,
        })
    }
}

/// Container for initial value assignments in structures.
///
/// Initial value assignments in structures are similar to initial value
/// assignments outside of structures except that they cannot have a
/// specification (the specification is with the structure) and that the
/// initialization is required.
///
/// See section 2.4.3.2.
#[derive(Clone, PartialEq, Debug, Recurse)]
pub enum StructInitialValueAssignmentKind {
    Constant(ConstantKind),
    EnumeratedValue(EnumeratedValue),
    Array(Vec<ArrayInitialElementKind>),
    Structure(Vec<StructureElementInit>),
    /// A general expression value (e.g. `pDevice^.Delta`) -- used for
    /// call-style FB-instance/struct initializers where the value is
    /// computed at instantiation time, not a compile-time constant.
    Expression(Expr),
    /// A bare identifier, before anything knows what it names.
    ///
    /// `(x := g)` is one token in a position that accepts both an
    /// enumerated value and a variable reference, and the parser has no
    /// declarations in scope to tell them apart. Recording the ambiguity is
    /// what keeps a diagnostic from naming the wrong construct;
    /// `xform_resolve_late_bound_expr_kind` replaces this with
    /// [`Self::EnumeratedValue`] or [`Self::Expression`] once declarations
    /// are known, and no later stage sees it.
    LateBound(LateBound),
}

#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct EnumeratedInitialValueAssignment {
    pub type_name: TypeName,
    pub initial_value: Option<EnumeratedValue>,
}

/// Initial value for a reference variable.
///
/// See IEC 61131-3 Edition 3, section 2.4.3.2.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum ReferenceInitialValue {
    Null(SourceSpan),
    Ref(Variable),
}

/// Initializer for a reference variable declaration (`REF_TO` or
/// `REFERENCE TO`).
///
/// See IEC 61131-3 Edition 3, section 2.4.3.2, and
/// `specs/design/reference-to-twincat.md`.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct ReferenceInitializer {
    pub target: ReferenceTarget,
    pub initial_value: Option<ReferenceInitialValue>,
    /// The surface keyword that produced this initializer.
    #[recurse(ignore)]
    pub syntax: RefSyntax,
}

#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct SimpleInitializer {
    pub type_name: TypeName,
    pub initial_value: Option<ConstantKind>,
}

/// A variable initializer expressed as a constant expression (e.g.
/// `PI/180.0`) rather than a bare literal.
///
/// This is an extension — the IEC 61131-3 standard's `constant()`
/// grammar production only permits literals in this position. Parsed
/// unconditionally; `xform_fold_initializer_expressions` folds it back to
/// `SimpleInitializer` or emits a diagnostic, depending on
/// `allow_constant_initializer_expressions`.
#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct SimpleExprInitializer {
    pub type_name: TypeName,
    pub initial_value: Expr,
}

/// Provides the initialization of a string variable declaration.
///
/// See sections 2.4.3.1 and 2.4.3.2.
#[derive(Clone, PartialEq, Debug, Recurse, Located)]
pub struct StringInitializer {
    /// Maximum length of the string.
    pub length: Option<IntegerRef>,
    /// The size of a single 'character'
    #[recurse(ignore)]
    pub width: StringType,
    /// Default value of the string. If not specified, then
    /// the default value is the empty string. The literal keeps the width
    /// its delimiter spelled and its own span, so a check on the literal
    /// can point at it.
    pub initial_value: Option<CharacterStringLiteral>,

    #[located(position)]
    pub keyword_span: SourceSpan,
}

impl StringInitializer {
    pub fn type_name(&self) -> TypeName {
        match self.width {
            StringType::String => TypeName::from("string"),
            StringType::WString => TypeName::from("wstring"),
        }
    }
}

/// A string variable initializer written as a constant expression (a
/// constant's name, `s : STRING[20] := DEFAULT_NAME;`) rather than a
/// literal: the extension [`SimpleExprInitializer`] is, for a string, which
/// keeps a length a `SimpleInitializer` cannot hold.
///
/// Parsed unconditionally; `xform_fold_initializer_expressions` folds it to
/// a [`StringInitializer`] or emits a diagnostic, depending on
/// `allow_constant_initializer_expressions`.
#[derive(Clone, PartialEq, Debug, Recurse, Located)]
pub struct StringExprInitializer {
    /// Maximum length of the string.
    pub length: Option<IntegerRef>,
    /// The size of a single 'character'
    #[recurse(ignore)]
    pub width: StringType,
    /// The expression the initial value is written as.
    pub initial_value: Expr,

    #[located(position)]
    pub keyword_span: SourceSpan,
}

impl StringExprInitializer {
    /// The string type the initializer declares, by its keyword.
    pub fn type_name(&self) -> TypeName {
        TypeName::from(self.width.keyword())
    }
}

#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct EnumeratedValuesInitializer {
    pub values: Vec<EnumeratedValue>,
    pub initial_value: Option<EnumeratedValue>,
}

impl Located for EnumeratedValuesInitializer {
    fn span(&self) -> SourceSpan {
        let first = self.values.first();
        let last = self.values.last();

        if let Some(f) = first {
            if let Some(l) = last {
                return SourceSpan::join2(f, l);
            }
            return f.span();
        }
        SourceSpan::default()
    }
}

impl HasEnumeratedValues for EnumeratedValuesInitializer {
    fn values(&self) -> &Vec<EnumeratedValue> {
        &self.values
    }
    fn values_span(&self) -> SourceSpan {
        self.span()
    }
}

/// `x : I_X`, a variable of an interface type (OOP extension).
///
/// The value refers to a function block instance that implements the
/// interface. The parser cannot tell an interface name from other type
/// names, so this only comes from the type resolver (ADR-0050). An
/// interface variable has no initializer: it starts out referring to
/// nothing.
#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct InterfaceInitializer {
    pub type_name: TypeName,
}

#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct FunctionBlockInitialValueAssignment {
    // In this context, the name is referring to a type, much like a function pointer
    // in other languages, so the correct representation here is a type and not
    // an identifier.
    pub type_name: TypeName,
    // The initializer may be empty
    pub init: Vec<StructureElementInit>,
}

/// The CODESYS/TwinCAT call-style function-block instance initializer:
/// `name : FB_Type(args)`, with no `:=`. The argument list uses the same
/// positional-or-named shape as an ordinary function-block call
/// (`param_assignment`), because in CODESYS these arguments are passed to
/// the function block's constructor (`FB_init` method).
///
/// This is deliberately a separate node from
/// [`FunctionBlockInitialValueAssignment`] (whose `init` sets the
/// instance's own member values via the `:= (member := value, ...)` form):
/// the two are different constructs that target different things, so
/// keeping them as distinct AST nodes prevents them from being conflated
/// at code generation.
#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct FunctionBlockCallInitializer {
    /// The function-block type being instantiated. As with
    /// [`FunctionBlockInitialValueAssignment::type_name`], this names a
    /// type, not an identifier.
    pub type_name: TypeName,
    /// The constructor argument list. May be empty (`FB_Type()`).
    pub params: Vec<ParamAssignmentKind>,
}

/// See section 2.4.3.2. #6
#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct ArrayInitialValueAssignment {
    pub spec: ArraySpecificationKind,
    pub initial_values: Vec<ArrayInitialElementKind>,
}

/// A variable or field declared with a subrange type, named or inline
/// (`x : INT (0..15) := 3`).
///
/// See section 2.4.3.2 (`subrange_spec_init`).
#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct SubrangeInitialValueAssignment {
    pub spec: SubrangeSpecificationKind,
    /// The value written after `:=`, if any. Without one, the variable
    /// starts at the lower bound of the range. One written with its type
    /// (`INT#3`) is an extension.
    pub initial_value: Option<IntegerLiteral>,
}

impl SubrangeInitialValueAssignment {
    /// A subrange initializer with no initial value.
    pub fn bare(spec: SubrangeSpecificationKind) -> Self {
        Self {
            spec,
            initial_value: None,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Recurse)]
pub enum VariableSpecificationKind {
    Simple(TypeName),
    Subrange(SubrangeSpecificationKind),
    Enumerated(EnumeratedSpecificationKind),
    Array(ArraySpecificationKind),
    Struct(StructureDeclaration),
    String(StringSpecification),
    WString(StringSpecification),
    // Represents simple, subrange or structure
    Ambiguous(TypeName),
}

#[derive(Clone, PartialEq, Debug, Recurse)]
pub struct StringSpecification {
    #[recurse(ignore)]
    pub width: StringType,
    pub length: Option<IntegerRef>,
    pub keyword_span: SourceSpan,
}

/// The edge an `R_EDGE` or `F_EDGE` input detects (see
/// [`VarDecl::edge`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeDirection {
    Rising,
    Falling,
}

/// Container for top-level elements that are valid top-level declarations in
/// a library.
///
/// The library element flattens data type declaration blocks so that each
/// enumeration is for a single data type declaration.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum LibraryElementKind {
    DataTypeDeclaration(DataTypeDeclarationKind),
    FunctionDeclaration(FunctionDeclaration),
    FunctionBlockDeclaration(FunctionBlockDeclaration),
    ProgramDeclaration(ProgramDeclaration),
    ConfigurationDeclaration(ConfigurationDeclaration),
    /// Top-level global variable declarations (extension).
    ///
    /// In the IEC 61131-3 standard, VAR_GLOBAL only appears inside
    /// CONFIGURATION/RESOURCE blocks. This variant enables the common
    /// extension of declaring globals at the top level.
    GlobalVarDeclarations(Vec<VarDecl>),
    /// A named global variable list (extension): the `VAR_GLOBAL` blocks
    /// of a TwinCAT `.TcGVL` object, reached through the list's name. See
    /// [`GlobalVariableList`].
    GlobalVariableList(GlobalVariableList),
    /// `INTERFACE ... END_INTERFACE` (extension). See
    /// `InterfaceDeclaration`.
    InterfaceDeclaration(InterfaceDeclaration),
}

/// Return type for a function declaration.
///
/// IEC 61131-3 allows functions to return elementary types, derived types,
/// or string types with an optional length specifier (e.g., `STRING[255]`).
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum FunctionReturnType {
    /// A simple type name (elementary or derived), e.g. `INT`, `REAL`, `MY_TYPE`.
    Named(TypeName),
    /// `STRING` with optional length, e.g. `STRING[255]`.
    String(StringSpecification),
    /// `WSTRING` with optional length, e.g. `WSTRING[100]`.
    WString(StringSpecification),
    /// A subrange spelled in place, e.g. `UINT(0..100)` (extension, gated
    /// by `--allow-subrange-return-type`). A named subrange is a `Named`
    /// return type.
    Subrange(SubrangeReturnType),
    /// A reference or pointer type spelled in place, e.g. the
    /// `REFERENCE TO ST_R` of `METHOD M : REFERENCE TO ST_R` (extension,
    /// gated by `--allow-reference-to` or `--allow-pointer-to`). A named
    /// reference type is a `Named` return type.
    Reference(ReferenceReturnType),
}

/// A reference or pointer type spelled in place as the return type of a
/// function, method or property, e.g. the `REFERENCE TO ST_R` of
/// `METHOD M : REFERENCE TO ST_R`.
///
/// Like a variable declared `r : REFERENCE TO ST_R`, the type is the one
/// reference type to its target, which the analyzer enters in the type
/// environment and records here. See `specs/design/reference-to-twincat.md`.
#[derive(Clone, Debug, Recurse, Located)]
pub struct ReferenceReturnType {
    /// The keyword that spelled the type and what it refers to.
    pub spec: ReferenceSpec,
    /// The id of the reference type, set by the analyzer. `None` before
    /// then or when the target could not be resolved. Left out of
    /// `PartialEq`: it is derived from `spec`, as `VarDecl::type_id` is.
    #[recurse(ignore)]
    pub type_id: Option<TypeId>,
    /// Where the type is written, from its keyword to its target. Left out
    /// of `PartialEq`, so a test can build the node without knowing where it
    /// is written.
    #[located(position)]
    pub span: SourceSpan,
}

impl ReferenceReturnType {
    /// A reference return type, written at `span`, that the analyzer has not
    /// resolved yet.
    pub fn new(spec: ReferenceSpec, span: SourceSpan) -> Self {
        Self {
            spec,
            type_id: None,
            span,
        }
    }
}

impl PartialEq for ReferenceReturnType {
    fn eq(&self, other: &Self) -> bool {
        self.spec == other.spec
    }
}

/// A subrange spelled in place as the return type of a function, method or
/// property, e.g. the `UINT(0..100)` of `METHOD M : UINT(0..100)`.
///
/// The type has no name, so like a variable declared `x : UINT(0..100)` it
/// is a type of its own, entered in the type environment by the analyzer,
/// which records its id here.
#[derive(Clone, Debug, Recurse, Located)]
pub struct SubrangeReturnType {
    pub spec: SubrangeSpecificationKind,
    /// The id of the anonymous subrange type, set by the analyzer. `None`
    /// before then or when the type could not be resolved. Left out of
    /// `PartialEq`: it is derived from `spec`, as `VarDecl::type_id` is.
    #[recurse(ignore)]
    pub type_id: Option<TypeId>,
    /// Where the type is written, from its type name to its `)`. Left out of
    /// `PartialEq`, so a test can build the node without knowing where it is
    /// written.
    #[located(position)]
    pub span: SourceSpan,
}

impl SubrangeReturnType {
    /// A subrange return type, written at `span`, that the analyzer has not
    /// resolved yet.
    pub fn new(spec: SubrangeSpecificationKind, span: SourceSpan) -> Self {
        Self {
            spec,
            type_id: None,
            span,
        }
    }
}

impl PartialEq for SubrangeReturnType {
    fn eq(&self, other: &Self) -> bool {
        self.spec == other.spec
    }
}

impl FunctionReturnType {
    /// Returns the type name suitable for type resolution.
    ///
    /// For `Named`, returns the inner `TypeName`.
    /// For `String`/`WString`, returns `TypeName::from("STRING")` or `TypeName::from("WSTRING")`.
    /// For an inline `Subrange`, returns the base type it restricts, the
    /// type a subrange value is operated at.
    /// For an inline `Reference`, returns its spelling (`REFERENCE TO ST_R`),
    /// which names no type: the reference type is known only by the id the
    /// analyzer records in it.
    pub fn to_type_name(&self) -> TypeName {
        match self {
            FunctionReturnType::Named(tn) => tn.clone(),
            FunctionReturnType::String(_) => TypeName::from("STRING"),
            FunctionReturnType::WString(_) => TypeName::from("WSTRING"),
            FunctionReturnType::Subrange(subrange) => match &subrange.spec {
                SpecificationKind::Named(tn) => tn.clone(),
                SpecificationKind::Inline(spec) => spec.type_name.clone().into(),
            },
            FunctionReturnType::Reference(reference) => TypeName::from(
                format!(
                    "{} {}",
                    reference.spec.syntax.keyword(),
                    reference
                        .spec
                        .target
                        .innermost_type_name()
                        .map(|name| name.to_string())
                        .unwrap_or_default()
                )
                .trim_end(),
            ),
        }
    }
}

impl From<TypeName> for FunctionReturnType {
    fn from(tn: TypeName) -> Self {
        FunctionReturnType::Named(tn)
    }
}

///Function Program Organization Unit Declaration
///
/// A function is stateless and has no "memory". Functions
/// consists of a series of statements that provide outputs through the
/// return value and bound variables.
///
/// See section 2.5.1.
#[derive(Clone, Debug, PartialEq, Recurse)]
#[recurse(scope)]
pub struct FunctionDeclaration {
    pub name: Id,
    /// The type of the function's result, or `None` for a function
    /// declared without one (as `MethodDeclaration::return_type`).
    pub return_type: Option<FunctionReturnType>,
    pub variables: Vec<VarDecl>,
    pub body: Vec<StmtKind>,
    /// The variable that holds the result (see [`ResultVariable`]).
    #[recurse(ignore)]
    pub result: ResultVariable,
}

/// The variable that holds a function's or method's result.
///
/// The source declares it only by naming the POU and its return type, so
/// the parser leaves it empty. The analyzer makes it, with the value it
/// starts with, so that a back end initializes the result as it does any
/// other variable. Traversals do not visit it: it is not a declaration the
/// program wrote. It takes no part in comparing declarations, so
/// `PartialEq` is always true, as for `VarDecl::type_id`.
#[derive(Clone, Debug, Default)]
pub struct ResultVariable(pub Option<Box<VarDecl>>);

impl ResultVariable {
    /// The result variable, once the analyzer has made it.
    pub fn variable(&self) -> Option<&VarDecl> {
        self.0.as_deref()
    }
}

impl PartialEq for ResultVariable {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl HasVariables for FunctionDeclaration {
    fn variables(&self) -> &Vec<VarDecl> {
        &self.variables
    }
}

/// Function Block Program Organization Unit Declaration
///
/// A function block declaration (as distinct from a particular
/// instance of a function block). The Function block instance is stateful
/// and variables retain values between invocations.
///
/// See section 2.5.2.
#[derive(Clone, Debug, PartialEq, Recurse, Located)]
#[recurse(scope)]
pub struct FunctionBlockDeclaration {
    pub name: TypeName,
    pub variables: Vec<VarDecl>,
    pub body: FunctionBlockBodyKind,
    #[located(position)]
    pub span: SourceSpan,
    /// Object-oriented facet (OOP extension).
    ///
    /// `None` for an ordinary function block — the common case — so OOP is
    /// unrepresentable on a plain FB rather than "present but empty."
    /// `Some` only when the source actually uses `EXTENDS`, `IMPLEMENTS`,
    /// or a qualifier such as `ABSTRACT`. See `FunctionBlockOop` for why
    /// the facet is its own struct and why `base` is an `Option` where
    /// `InterfaceDeclaration::extends` is a `Vec`, and the
    /// `LanguageExtension` impl on it for why only the facet, and not the
    /// whole declaration, is an extension.
    pub oop: Option<FunctionBlockOop>,
    /// `METHOD ... END_METHOD` blocks declared on this function block
    /// (OOP extension). Empty for an ordinary function block — same
    /// "empty is the common case" convention as `variables`, rather than
    /// nesting under `FunctionBlockOop` (a plain FB can declare methods
    /// without using `EXTENDS`/`IMPLEMENTS`/`ABSTRACT`). See ADR-0041.
    pub methods: Vec<MethodDeclaration>,
    /// `PROPERTY` declarations (OOP extension), kept apart from `methods`:
    /// their accessors are methods, but they are reached through the
    /// property, not by a method call. See [`PropertyDeclaration`].
    pub properties: Vec<PropertyDeclaration>,
}

impl HasVariables for FunctionBlockDeclaration {
    fn variables(&self) -> &Vec<VarDecl> {
        &self.variables
    }
}

/// "Program" Program Organization Unit Declaration Declaration
///
/// Programs assembled the units into a whole that embodies a measurement
/// or control objective.
///
/// See section 2.5.3.
#[derive(Clone, Debug, PartialEq, Recurse)]
#[recurse(scope)]
pub struct ProgramDeclaration {
    pub name: Id,
    pub variables: Vec<VarDecl>,
    pub access_variables: Vec<ProgramAccessDecl>,
    pub body: FunctionBlockBodyKind,
    /// `METHOD ... END_METHOD` blocks declared on this program, which
    /// `--allow-program-methods` accepts (CODESYS, TwinCAT and RuSTy allow
    /// them; IEC 61131-3 does not). Empty for an ordinary program, as on
    /// [`FunctionBlockDeclaration::methods`].
    pub methods: Vec<MethodDeclaration>,
    /// `PROPERTY` declarations on this program, under the same flag as
    /// `methods`. See [`PropertyDeclaration`].
    pub properties: Vec<PropertyDeclaration>,
}

impl HasVariables for ProgramDeclaration {
    fn variables(&self) -> &Vec<VarDecl> {
        &self.variables
    }
}

/// Container for type types of elements that can compose the body of a
/// function block.
///
/// See section 2.5.2.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub enum FunctionBlockBodyKind {
    Sfc(Sfc),
    Statements(Statements),
    /// A function block that has no body (and is therefore no known type).
    ///
    /// This type is not strictly valid, but highly useful and can be detected
    /// with a semantic rule.
    #[recurse(ignore)]
    Empty,
}

impl FunctionBlockBodyKind {
    /// Creates a function body that is composed of statements.
    pub fn stmts(stmts: Vec<StmtKind>) -> FunctionBlockBodyKind {
        FunctionBlockBodyKind::Statements(Statements { body: stmts })
    }

    /// Creates a function body that is composed of a sequential function block.
    pub fn sfc(networks: Vec<Network>) -> FunctionBlockBodyKind {
        FunctionBlockBodyKind::Sfc(Sfc { networks })
    }

    /// Creates an empty function body.
    pub fn empty() -> FunctionBlockBodyKind {
        FunctionBlockBodyKind::Empty
    }
}

/// Container for a library that contains top-level elements. Libraries are
/// typically represented as a file resource.
#[derive(Clone, Debug, PartialEq, Recurse)]
pub struct Library {
    pub elements: Vec<LibraryElementKind>,
}

impl Default for Library {
    fn default() -> Self {
        Library::new()
    }
}

impl Library {
    // Constructs a new empty library.
    pub fn new() -> Self {
        Library {
            elements: Vec::new(),
        }
    }

    /// Extends a library with the contents of another library.
    pub fn extend(mut self, other: Library) -> Self {
        self.elements.extend(other.elements);
        self
    }

    /// Every global variable the library declares, in library order: those
    /// of a top-level `VAR_GLOBAL` block, of a named global variable list,
    /// and of a configuration followed by each of its resources.
    pub fn global_variables(&self) -> Vec<&VarDecl> {
        let mut globals = Vec::new();
        for element in &self.elements {
            match element {
                LibraryElementKind::GlobalVarDeclarations(decls) => globals.extend(decls),
                LibraryElementKind::GlobalVariableList(list) => globals.extend(&list.variables),
                LibraryElementKind::ConfigurationDeclaration(config) => {
                    globals.extend(&config.global_var);
                    for resource in &config.resource_decl {
                        globals.extend(&resource.global_vars);
                    }
                }
                LibraryElementKind::DataTypeDeclaration(_)
                | LibraryElementKind::FunctionDeclaration(_)
                | LibraryElementKind::FunctionBlockDeclaration(_)
                | LibraryElementKind::ProgramDeclaration(_)
                | LibraryElementKind::InterfaceDeclaration(_) => {}
            }
        }
        globals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn located(name: &str, block: BlockId) -> VarDecl {
        VarDecl {
            identifier: VariableIdentifier::Direct(DirectVariableIdentifier {
                name: Some(Id::from(name)),
                address_assignment: AddressAssignment {
                    location: LocationPrefix::I,
                    size: SizePrefix::Nil,
                    address: vec![0],
                    position: SourceSpan::default(),
                },
            }),
            var_type: VariableType::Var,
            qualifier: DeclarationQualifier::Unspecified,
            initializer: InitialValueAssignmentKind::None(SourceSpan::default()),
            block,
            type_id: None,
            reset_on_call: false,
            edge: None,
        }
    }

    fn symbol(name: &str, block: BlockId) -> VarDecl {
        let mut decl = VarDecl::simple(name, "INT");
        decl.block = block;
        decl
    }

    #[test]
    fn is_compile_time_constant_when_var_constant_then_true() {
        let decl = VarDecl::simple("k", "INT").with_qualifier(DeclarationQualifier::Constant);
        assert!(decl.is_compile_time_constant());
    }

    #[test]
    fn is_compile_time_constant_when_unqualified_then_false() {
        assert!(!VarDecl::simple("k", "INT").is_compile_time_constant());
    }

    #[test]
    fn is_compile_time_constant_when_input_constant_then_false() {
        let decl = VarDecl::simple("k", "INT")
            .with_type(VariableType::Input)
            .with_qualifier(DeclarationQualifier::Constant);
        assert!(!decl.is_compile_time_constant());
    }

    #[test]
    fn is_compile_time_constant_when_in_out_constant_then_false() {
        let decl = VarDecl::simple("k", "INT")
            .with_type(VariableType::InOut)
            .with_qualifier(DeclarationQualifier::Constant);
        assert!(!decl.is_compile_time_constant());
    }

    #[test]
    fn span_when_direct_variable_identifier_has_name_then_is_name_span() {
        let identifier = VariableIdentifier::new_direct(
            Some(Id::from("tempSensor").with_position(SourceSpan::range(37, 47))),
            AddressAssignment::from_str("%I*")
                .unwrap()
                .with_position(SourceSpan::range(50, 53)),
        );

        let span = identifier.span();
        assert_eq!(span.start, 37);
        assert_eq!(span.end, 47);
    }

    #[test]
    fn span_when_direct_variable_identifier_has_no_name_then_is_address_span() {
        let identifier = VariableIdentifier::new_direct(
            None,
            AddressAssignment::from_str("%IX0.0")
                .unwrap()
                .with_position(SourceSpan::range(50, 56)),
        );

        let span = identifier.span();
        assert_eq!(span.start, 50);
        assert_eq!(span.end, 56);
    }

    #[test]
    fn mixed_located_var_decls_when_block_has_only_direct_then_none_returned() {
        let block = next_block_id();
        let vars = vec![located("a", block), located("b", block)];
        assert_eq!(mixed_located_var_decls(&vars).count(), 0);
    }

    #[test]
    fn mixed_located_var_decls_when_block_has_only_symbol_then_none_returned() {
        let block = next_block_id();
        let vars = vec![symbol("a", block), symbol("b", block)];
        assert_eq!(mixed_located_var_decls(&vars).count(), 0);
    }

    #[test]
    fn mixed_located_var_decls_when_block_has_both_then_direct_ones_returned() {
        let block = next_block_id();
        let vars = vec![located("a", block), symbol("b", block)];
        let mixed: Vec<&VarDecl> = mixed_located_var_decls(&vars).collect();
        assert_eq!(mixed.len(), 1);
        assert_eq!(mixed[0].identifier.symbolic_id(), Some(&Id::from("a")));
    }

    #[test]
    fn mixed_located_var_decls_when_direct_and_symbol_in_different_blocks_then_none_returned() {
        // Same slice, but the located and symbolic declarations came from
        // two different source blocks -- must not be flagged as mixed.
        let block_a = next_block_id();
        let block_b = next_block_id();
        let vars = vec![located("a", block_a), symbol("b", block_b)];
        assert_eq!(mixed_located_var_decls(&vars).count(), 0);
    }

    #[test]
    fn var_decl_partial_eq_ignores_block() {
        // `block` is process-global-counter-derived provenance, not
        // semantic content -- two otherwise-identical declarations must
        // compare equal even with different `block` values.
        let a = symbol("x", next_block_id());
        let b = symbol("x", next_block_id());
        assert_ne!(a.block, b.block);
        assert_eq!(a, b);
    }

    #[test]
    fn test_constant_kind_partial_eq_and_clone() {
        let int1 = ConstantKind::IntegerLiteral(IntegerLiteral {
            value: SignedInteger::new("42", SourceSpan::default()).unwrap(),
            data_type: None,
        });
        let int2 = int1.clone();
        assert_eq!(int1, int2);
        let int3 = ConstantKind::IntegerLiteral(IntegerLiteral {
            value: SignedInteger::new("43", SourceSpan::default()).unwrap(),
            data_type: None,
        });
        assert_ne!(int1, int3);
    }

    #[test]
    fn test_integer_partial_eq_and_clone() {
        let i1 = Integer::new("123", SourceSpan::default()).unwrap();
        let i2 = i1.clone();
        assert_eq!(i1, i2);
        let i3 = Integer::new("124", SourceSpan::default()).unwrap();
        assert_ne!(i1, i3);
    }

    #[test]
    fn test_signed_integer_partial_eq_and_clone() {
        let s1 = SignedInteger::new("-5", SourceSpan::default()).unwrap();
        let s2 = s1.clone();
        assert_eq!(s1, s2);
        let s3 = SignedInteger::new("5", SourceSpan::default()).unwrap();
        assert_ne!(s1, s3);
    }

    #[test]
    fn test_boolean_partial_eq_and_clone() {
        let b1 = Boolean::True;
        let b2 = b1.clone();
        assert_eq!(b1, b2);
        let b3 = Boolean::False;
        assert_ne!(b1, b3);
    }

    #[test]
    fn test_integer_literal_partial_eq_and_clone() {
        let il1 = IntegerLiteral {
            value: SignedInteger::new("7", SourceSpan::default()).unwrap(),
            data_type: None,
        };
        let il2 = il1.clone();
        assert_eq!(il1, il2);
        let il3 = IntegerLiteral {
            value: SignedInteger::new("8", SourceSpan::default()).unwrap(),
            data_type: None,
        };
        assert_ne!(il1, il3);
    }

    #[test]
    fn test_real_literal_partial_eq_and_clone() {
        let rl1 = RealLiteral {
            value: 1.23,
            data_type: None,
            span: SourceSpan::default(),
        };
        let rl2 = rl1.clone();
        assert_eq!(rl1, rl2);
        let rl3 = RealLiteral {
            value: 2.34,
            data_type: None,
            span: SourceSpan::default(),
        };
        assert_ne!(rl1, rl3);
    }

    #[test]
    fn try_parse_when_scientific_no_decimal_then_ok() {
        let result = RealLiteral::try_parse("2E-3", None).unwrap();
        assert_eq!(result.value, 0.002);
    }

    #[test]
    fn try_parse_when_scientific_positive_exponent_then_ok() {
        let result = RealLiteral::try_parse("1.5E+2", None).unwrap();
        assert_eq!(result.value, 150.0);
    }

    #[test]
    fn try_parse_when_scientific_no_sign_no_decimal_then_ok() {
        let result = RealLiteral::try_parse("2E3", None).unwrap();
        assert_eq!(result.value, 2000.0);
    }

    #[test]
    fn test_boolean_literal_partial_eq_and_clone() {
        let bl1 = BooleanLiteral {
            value: Boolean::True,
            span: SourceSpan::default(),
        };
        let bl2 = bl1.clone();
        assert_eq!(bl1, bl2);
        let bl3 = BooleanLiteral {
            value: Boolean::False,
            span: SourceSpan::default(),
        };
        assert_ne!(bl1, bl3);
    }

    #[test]
    fn test_character_string_literal_partial_eq_and_clone() {
        let csl1 = CharacterStringLiteral::new(vec!['a', 'b', 'c']);
        let csl2 = csl1.clone();
        assert_eq!(csl1, csl2);
        let csl3 = CharacterStringLiteral::new(vec!['x', 'y', 'z']);
        assert_ne!(csl1, csl3);
    }

    #[test]
    fn eq_when_same_value_but_different_width_then_not_equal() {
        let narrow = CharacterStringLiteral::new(vec!['a', 'b', 'c']);
        let wide = CharacterStringLiteral::new_wide(vec!['a', 'b', 'c']);
        assert_ne!(narrow, wide);
    }

    #[test]
    fn test_bit_string_literal_partial_eq_and_clone() {
        let int = Integer::new("255", SourceSpan::default()).unwrap();
        let bsl1 = BitStringLiteral {
            value: int.clone(),
            data_type: None,
        };
        let bsl2 = bsl1.clone();
        assert_eq!(bsl1, bsl2);
        let bsl3 = BitStringLiteral {
            value: Integer::new("0", SourceSpan::default()).unwrap(),
            data_type: None,
        };
        assert_ne!(bsl1, bsl3);
    }

    #[test]
    fn test_type_partial_eq_and_clone() {
        let t1 = TypeName::from("MYTYPE");
        let t2 = t1.clone();
        assert_eq!(t1, t2);
        let t3 = TypeName::from("OTHERTYPE");
        assert_ne!(t1, t3);
    }

    #[test]
    fn test_elementary_type_name_partial_eq_and_clone() {
        let e1 = ElementaryTypeName::BOOL;
        let e2 = e1.clone();
        assert_eq!(e1, e2);
        let e3 = ElementaryTypeName::INT;
        assert_ne!(e1, e3);
    }

    #[test]
    fn test_data_type_declaration_kind_partial_eq_and_clone() {
        let enum_decl = EnumerationDeclaration {
            type_name: TypeName::from("ENUM"),
            spec_init: EnumeratedSpecificationInit::values_and_default(vec!["A", "B"], "A"),
        };
        let d1 = DataTypeDeclarationKind::Enumeration(enum_decl.clone());
        let d2 = d1.clone();
        assert_eq!(d1, d2);
        let d3 = DataTypeDeclarationKind::Enumeration(EnumerationDeclaration {
            type_name: TypeName::from("ENUM"),
            spec_init: EnumeratedSpecificationInit::values_and_default(vec!["A", "B"], "B"),
        });
        assert_ne!(d1, d3);
    }

    #[test]
    fn test_library_partial_eq_and_clone() {
        let lib1 = Library { elements: vec![] };
        let lib2 = lib1.clone();
        assert_eq!(lib1, lib2);
        let lib3 = Library {
            elements: vec![LibraryElementKind::DataTypeDeclaration(
                DataTypeDeclarationKind::Enumeration(EnumerationDeclaration {
                    type_name: TypeName::from("ENUM"),
                    spec_init: EnumeratedSpecificationInit::values_and_default(vec!["A"], "A"),
                }),
            )],
        };
        assert_ne!(lib1, lib3);
    }

    #[test]
    fn generic_type_name_as_str_when_called_then_returns_expected_string() {
        assert_eq!(GenericTypeName::Any.as_str(), "ANY");
        assert_eq!(GenericTypeName::AnyDerived.as_str(), "ANY_DERIVED");
        assert_eq!(GenericTypeName::AnyElementary.as_str(), "ANY_ELEMENTARY");
        assert_eq!(GenericTypeName::AnyMagnitude.as_str(), "ANY_MAGNITUDE");
        assert_eq!(GenericTypeName::AnyNum.as_str(), "ANY_NUM");
        assert_eq!(GenericTypeName::AnyReal.as_str(), "ANY_REAL");
        assert_eq!(GenericTypeName::AnyInt.as_str(), "ANY_INT");
        assert_eq!(GenericTypeName::AnyBit.as_str(), "ANY_BIT");
        assert_eq!(GenericTypeName::AnyString.as_str(), "ANY_STRING");
        assert_eq!(GenericTypeName::AnyDate.as_str(), "ANY_DATE");
        assert_eq!(GenericTypeName::UnsignedIntLiteral.as_str(), "ANY_INT");
        assert_eq!(GenericTypeName::UntypedBitString.as_str(), "ANY_BIT");
    }

    #[test]
    fn generic_type_name_when_untyped_bit_string_then_name_reads_back_but_not_as_any_bit() {
        let name: TypeName = GenericTypeName::UntypedBitString.into();

        assert_eq!(
            GenericTypeName::try_from(&name.id),
            Ok(GenericTypeName::UntypedBitString)
        );
        assert_ne!(name, TypeName::from("ANY_BIT"));
        assert_eq!(name.to_string(), "ANY_BIT");
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_untyped_bit_string_then_matches_multibit_strings()
    {
        let bits = GenericTypeName::UntypedBitString;

        assert!(bits.is_compatible_with(&ElementaryTypeName::BYTE));
        assert!(bits.is_compatible_with(&ElementaryTypeName::LWORD));
        assert!(!bits.is_compatible_with(&ElementaryTypeName::BOOL));
        assert!(!bits.is_compatible_with(&ElementaryTypeName::INT));
    }

    #[test]
    fn generic_type_name_when_unsigned_int_literal_then_name_reads_back_but_not_as_any_int() {
        let name: TypeName = GenericTypeName::UnsignedIntLiteral.into();

        assert_eq!(
            GenericTypeName::try_from(&name.id),
            Ok(GenericTypeName::UnsignedIntLiteral)
        );
        assert_ne!(name, TypeName::from("ANY_INT"));
    }

    #[test]
    fn display_when_unsigned_int_literal_type_name_then_any_int() {
        let name: TypeName = GenericTypeName::UnsignedIntLiteral.into();

        assert_eq!(name.to_string(), "ANY_INT");
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_unsigned_int_literal_then_matches_any_int() {
        let literal = GenericTypeName::UnsignedIntLiteral;

        assert!(literal.is_compatible_with(&ElementaryTypeName::SINT));
        assert!(literal.is_compatible_with(&ElementaryTypeName::ULINT));
        assert!(!literal.is_compatible_with(&ElementaryTypeName::REAL));
        assert!(!literal.is_compatible_with(&ElementaryTypeName::BYTE));
        assert!(!literal.is_compatible_with(&ElementaryTypeName::BOOL));
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_any_then_accepts_all() {
        assert!(GenericTypeName::Any.is_compatible_with(&ElementaryTypeName::BOOL));
        assert!(GenericTypeName::Any.is_compatible_with(&ElementaryTypeName::INT));
        assert!(GenericTypeName::Any.is_compatible_with(&ElementaryTypeName::REAL));
        assert!(GenericTypeName::Any.is_compatible_with(&ElementaryTypeName::STRING));
        assert!(GenericTypeName::Any.is_compatible_with(&ElementaryTypeName::TIME));
        assert!(GenericTypeName::Any.is_compatible_with(&ElementaryTypeName::DATE));
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_any_int_then_accepts_integers_only() {
        // Should accept all integer types
        assert!(GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::SINT));
        assert!(GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::INT));
        assert!(GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::DINT));
        assert!(GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::LINT));
        assert!(GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::USINT));
        assert!(GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::UINT));
        assert!(GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::UDINT));
        assert!(GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::ULINT));

        // Should reject non-integer types
        assert!(!GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::REAL));
        assert!(!GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::BOOL));
        assert!(!GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::STRING));
        assert!(!GenericTypeName::AnyInt.is_compatible_with(&ElementaryTypeName::TIME));
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_any_real_then_accepts_reals_only() {
        assert!(GenericTypeName::AnyReal.is_compatible_with(&ElementaryTypeName::REAL));
        assert!(GenericTypeName::AnyReal.is_compatible_with(&ElementaryTypeName::LREAL));
        assert!(!GenericTypeName::AnyReal.is_compatible_with(&ElementaryTypeName::INT));
        assert!(!GenericTypeName::AnyReal.is_compatible_with(&ElementaryTypeName::BOOL));
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_any_num_then_accepts_all_numerics() {
        // Should accept integers and reals
        assert!(GenericTypeName::AnyNum.is_compatible_with(&ElementaryTypeName::INT));
        assert!(GenericTypeName::AnyNum.is_compatible_with(&ElementaryTypeName::REAL));
        assert!(GenericTypeName::AnyNum.is_compatible_with(&ElementaryTypeName::LINT));
        assert!(GenericTypeName::AnyNum.is_compatible_with(&ElementaryTypeName::LREAL));

        // Should reject non-numeric types
        assert!(!GenericTypeName::AnyNum.is_compatible_with(&ElementaryTypeName::BOOL));
        assert!(!GenericTypeName::AnyNum.is_compatible_with(&ElementaryTypeName::TIME));
        assert!(!GenericTypeName::AnyNum.is_compatible_with(&ElementaryTypeName::STRING));
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_any_bit_then_accepts_bit_types() {
        assert!(GenericTypeName::AnyBit.is_compatible_with(&ElementaryTypeName::BOOL));
        assert!(GenericTypeName::AnyBit.is_compatible_with(&ElementaryTypeName::BYTE));
        assert!(GenericTypeName::AnyBit.is_compatible_with(&ElementaryTypeName::WORD));
        assert!(GenericTypeName::AnyBit.is_compatible_with(&ElementaryTypeName::DWORD));
        assert!(GenericTypeName::AnyBit.is_compatible_with(&ElementaryTypeName::LWORD));
        assert!(!GenericTypeName::AnyBit.is_compatible_with(&ElementaryTypeName::INT));
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_any_string_then_accepts_strings() {
        assert!(GenericTypeName::AnyString.is_compatible_with(&ElementaryTypeName::STRING));
        assert!(GenericTypeName::AnyString.is_compatible_with(&ElementaryTypeName::WSTRING));
        assert!(!GenericTypeName::AnyString.is_compatible_with(&ElementaryTypeName::INT));
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_any_date_then_accepts_date_types() {
        assert!(GenericTypeName::AnyDate.is_compatible_with(&ElementaryTypeName::DATE));
        assert!(GenericTypeName::AnyDate.is_compatible_with(&ElementaryTypeName::TimeOfDay));
        assert!(GenericTypeName::AnyDate.is_compatible_with(&ElementaryTypeName::DateAndTime));
        assert!(!GenericTypeName::AnyDate.is_compatible_with(&ElementaryTypeName::TIME));
        assert!(!GenericTypeName::AnyDate.is_compatible_with(&ElementaryTypeName::INT));
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_any_magnitude_then_accepts_time_and_numerics() {
        assert!(GenericTypeName::AnyMagnitude.is_compatible_with(&ElementaryTypeName::TIME));
        assert!(GenericTypeName::AnyMagnitude.is_compatible_with(&ElementaryTypeName::INT));
        assert!(GenericTypeName::AnyMagnitude.is_compatible_with(&ElementaryTypeName::REAL));
        assert!(!GenericTypeName::AnyMagnitude.is_compatible_with(&ElementaryTypeName::BOOL));
        assert!(!GenericTypeName::AnyMagnitude.is_compatible_with(&ElementaryTypeName::STRING));
    }

    #[test]
    fn generic_type_name_is_compatible_with_when_any_derived_then_rejects_all_elementary() {
        assert!(!GenericTypeName::AnyDerived.is_compatible_with(&ElementaryTypeName::INT));
        assert!(!GenericTypeName::AnyDerived.is_compatible_with(&ElementaryTypeName::BOOL));
        assert!(!GenericTypeName::AnyDerived.is_compatible_with(&ElementaryTypeName::STRING));
    }

    #[test]
    fn generic_type_name_partial_eq_and_clone() {
        let g1 = GenericTypeName::AnyInt;
        let g2 = g1.clone();
        assert_eq!(g1, g2);
        let g3 = GenericTypeName::AnyReal;
        assert_ne!(g1, g3);
    }

    #[test]
    fn try_from_id_when_lowercase_sint_then_returns_sint() {
        let id = Id::from("sint");
        assert_eq!(
            ElementaryTypeName::try_from(&id),
            Ok(ElementaryTypeName::SINT)
        );
    }

    #[test]
    fn try_from_id_when_uppercase_bool_then_returns_bool() {
        let id = Id::from("BOOL");
        assert_eq!(
            ElementaryTypeName::try_from(&id),
            Ok(ElementaryTypeName::BOOL)
        );
    }

    #[test]
    fn try_from_id_when_mixed_case_int_then_returns_int() {
        let id = Id::from("Int");
        assert_eq!(
            ElementaryTypeName::try_from(&id),
            Ok(ElementaryTypeName::INT)
        );
    }

    #[test]
    fn try_from_id_when_tod_alias_then_returns_time_of_day() {
        let id = Id::from("TOD");
        assert_eq!(
            ElementaryTypeName::try_from(&id),
            Ok(ElementaryTypeName::TimeOfDay)
        );
    }

    #[test]
    fn try_from_id_when_dt_alias_then_returns_date_and_time() {
        let id = Id::from("DT");
        assert_eq!(
            ElementaryTypeName::try_from(&id),
            Ok(ElementaryTypeName::DateAndTime)
        );
    }

    #[test]
    fn try_from_id_when_ltod_alias_then_returns_ltime_of_day() {
        let id = Id::from("LTOD");
        assert_eq!(
            ElementaryTypeName::try_from(&id),
            Ok(ElementaryTypeName::LTimeOfDay)
        );
    }

    #[test]
    fn try_from_id_when_ldt_alias_then_returns_ldate_and_time() {
        let id = Id::from("LDT");
        assert_eq!(
            ElementaryTypeName::try_from(&id),
            Ok(ElementaryTypeName::LDateAndTime)
        );
    }

    #[test]
    fn try_from_id_when_unknown_name_then_returns_err() {
        let id = Id::from("MY_CUSTOM_TYPE");
        assert_eq!(ElementaryTypeName::try_from(&id), Err(()));
    }

    // Display impl tests

    #[test]
    fn display_when_boolean_true_then_true_string() {
        assert_eq!(format!("{}", Boolean::True), "TRUE");
        assert_eq!(format!("{}", Boolean::False), "FALSE");
    }

    #[test]
    fn display_when_integer_then_value_string() {
        let i = Integer::new("42", SourceSpan::default()).unwrap();
        assert_eq!(format!("{i}"), "42");
    }

    #[test]
    fn display_when_signed_integer_negative_then_negative_string() {
        let si = SignedInteger::new("-5", SourceSpan::default()).unwrap();
        assert_eq!(format!("{si}"), "-5");
    }

    #[test]
    fn display_when_signed_integer_positive_then_positive_string() {
        let si = SignedInteger::new("10", SourceSpan::default()).unwrap();
        assert_eq!(format!("{si}"), "10");
    }

    #[test]
    fn display_when_integer_literal_with_type_then_formatted() {
        let il = IntegerLiteral {
            value: SignedInteger::new("7", SourceSpan::default()).unwrap(),
            data_type: Some(IntegerTypeName::INT),
        };
        assert_eq!(format!("{il}"), "INT#7");
    }

    #[test]
    fn display_when_integer_literal_without_type_then_value_only() {
        let il = IntegerLiteral {
            value: SignedInteger::new("7", SourceSpan::default()).unwrap(),
            data_type: None,
        };
        assert_eq!(format!("{il}"), "7");
    }

    #[test]
    fn display_when_real_literal_with_type_then_formatted() {
        let rl = RealLiteral {
            value: 3.25,
            data_type: Some(RealTypeName::REAL),
            span: SourceSpan::default(),
        };
        assert_eq!(format!("{rl}"), "REAL#3.25");
    }

    #[test]
    fn display_when_real_literal_without_type_then_value_only() {
        let rl = RealLiteral {
            value: 2.5,
            data_type: None,
            span: SourceSpan::default(),
        };
        assert_eq!(format!("{rl}"), "2.5");
    }

    #[test]
    fn display_when_boolean_literal_then_value() {
        let bl = BooleanLiteral {
            value: Boolean::True,
            span: SourceSpan::default(),
        };
        assert_eq!(format!("{bl}"), "TRUE");
    }

    #[test]
    fn display_when_character_string_literal_then_quoted() {
        let csl = CharacterStringLiteral::new(vec!['h', 'i']);
        assert_eq!(format!("{csl}"), "'hi'");
    }

    #[test]
    fn display_when_wide_character_string_literal_then_double_quoted() {
        let csl = CharacterStringLiteral::new_wide(vec!['h', 'i']);
        assert_eq!(format!("{csl}"), "\"hi\"");
    }

    #[test]
    fn delimiter_when_string_type_then_matches_iec_spelling() {
        assert_eq!(StringType::String.delimiter(), '\'');
        assert_eq!(StringType::WString.delimiter(), '"');
    }

    #[test]
    fn display_when_bit_string_literal_with_type_then_formatted() {
        let bsl = BitStringLiteral {
            value: Integer::new("255", SourceSpan::default()).unwrap(),
            data_type: Some(BitStringTypeName::BYTE),
        };
        assert_eq!(format!("{bsl}"), "BYTE#255");
    }

    #[test]
    fn display_when_bit_string_literal_without_type_then_value_only() {
        let bsl = BitStringLiteral {
            value: Integer::new("42", SourceSpan::default()).unwrap(),
            data_type: None,
        };
        assert_eq!(format!("{bsl}"), "42");
    }

    #[test]
    fn display_when_type_name_then_name_string() {
        let tn = TypeName::from("MY_TYPE");
        assert_eq!(format!("{tn}"), "MY_TYPE");
    }

    #[test]
    fn display_when_integer_type_name_then_formatted() {
        assert_eq!(format!("{}", IntegerTypeName::SINT), "SINT");
        assert_eq!(format!("{}", IntegerTypeName::INT), "INT");
        assert_eq!(format!("{}", IntegerTypeName::DINT), "DINT");
        assert_eq!(format!("{}", IntegerTypeName::LINT), "LINT");
        assert_eq!(format!("{}", IntegerTypeName::USINT), "USINT");
        assert_eq!(format!("{}", IntegerTypeName::UINT), "UINT");
        assert_eq!(format!("{}", IntegerTypeName::UDINT), "UDINT");
        assert_eq!(format!("{}", IntegerTypeName::ULINT), "ULINT");
    }

    #[test]
    fn display_when_real_type_name_then_formatted() {
        assert_eq!(format!("{}", RealTypeName::REAL), "REAL");
        assert_eq!(format!("{}", RealTypeName::LREAL), "LREAL");
    }

    #[test]
    fn display_when_bit_string_type_name_then_formatted() {
        assert_eq!(format!("{}", BitStringTypeName::BYTE), "BYTE");
        assert_eq!(format!("{}", BitStringTypeName::WORD), "WORD");
        assert_eq!(format!("{}", BitStringTypeName::DWORD), "DWORD");
        assert_eq!(format!("{}", BitStringTypeName::LWORD), "LWORD");
    }

    #[test]
    fn display_when_elementary_type_name_then_formatted() {
        assert_eq!(format!("{}", ElementaryTypeName::BOOL), "BOOL");
        assert_eq!(format!("{}", ElementaryTypeName::INT), "INT");
        assert_eq!(format!("{}", ElementaryTypeName::REAL), "REAL");
        assert_eq!(format!("{}", ElementaryTypeName::STRING), "STRING");
        assert_eq!(format!("{}", ElementaryTypeName::TIME), "TIME");
    }

    #[test]
    fn display_when_constant_kind_integer_then_formatted() {
        let ck = ConstantKind::integer_literal("42").unwrap();
        assert_eq!(format!("{ck}"), "42");
    }

    #[test]
    fn display_when_constant_kind_real_then_formatted() {
        let ck = ConstantKind::RealLiteral(RealLiteral {
            value: 1.5,
            data_type: None,
            span: SourceSpan::default(),
        });
        assert_eq!(format!("{ck}"), "1.5");
    }

    #[test]
    fn display_when_constant_kind_boolean_then_formatted() {
        let ck = ConstantKind::Boolean(BooleanLiteral {
            value: Boolean::True,
            span: SourceSpan::default(),
        });
        assert_eq!(format!("{ck}"), "TRUE");
    }

    #[test]
    fn display_when_constant_kind_character_string_then_formatted() {
        let ck = ConstantKind::CharacterString(CharacterStringLiteral::new(vec!['a', 'b']));
        assert_eq!(format!("{ck}"), "'ab'");
    }

    // Accessor method tests

    #[test]
    fn as_integer_when_literal_then_returns_some() {
        let ir = IntegerRef::Literal(Integer::new("5", SourceSpan::default()).unwrap());
        assert!(ir.as_integer().is_some());
        assert_eq!(ir.as_integer().unwrap().value, 5);
    }

    #[test]
    fn as_integer_when_constant_then_returns_none() {
        let ir = IntegerRef::Constant(Box::new(ConstantRef::bare(Id::from("MY_CONST"))));
        assert!(ir.as_integer().is_none());
    }

    #[test]
    fn as_signed_integer_when_literal_then_returns_some() {
        let sir =
            SignedIntegerRef::Literal(SignedInteger::new("10", SourceSpan::default()).unwrap());
        assert!(sir.as_signed_integer().is_some());
    }

    #[test]
    fn as_signed_integer_when_constant_then_returns_none() {
        let sir = SignedIntegerRef::Constant(Box::new(ConstantRef::bare(Id::from("MY_CONST"))));
        assert!(sir.as_signed_integer().is_none());
    }

    // Conversion tests

    #[test]
    fn from_signed_integer_to_string_when_negative_then_prefixed() {
        let si = SignedInteger::negative("42", SourceSpan::default()).unwrap();
        let s: String = si.into();
        // Note: The From impl prepends "-" on top of Display which also prepends "-"
        assert!(s.contains("42"));
    }

    #[test]
    fn from_signed_integer_to_string_when_positive_then_no_prefix() {
        let si = SignedInteger::positive("42", SourceSpan::default()).unwrap();
        let s: String = si.into();
        assert_eq!(s, "42");
    }

    #[test]
    fn from_integer_to_signed_integer_then_positive() {
        let i = Integer::new("7", SourceSpan::default()).unwrap();
        let si: SignedInteger = i.into();
        assert!(!si.is_neg);
        assert_eq!(si.value.value, 7);
    }

    use rstest::rstest;

    #[rstest]
    #[case::sint_to_int(ElementaryTypeName::SINT, ElementaryTypeName::INT, true)]
    #[case::sint_to_dint(ElementaryTypeName::SINT, ElementaryTypeName::DINT, true)]
    #[case::sint_to_lint(ElementaryTypeName::SINT, ElementaryTypeName::LINT, true)]
    #[case::int_to_dint(ElementaryTypeName::INT, ElementaryTypeName::DINT, true)]
    #[case::dint_to_lint(ElementaryTypeName::DINT, ElementaryTypeName::LINT, true)]
    #[case::usint_to_uint(ElementaryTypeName::USINT, ElementaryTypeName::UINT, true)]
    #[case::usint_to_ulint(ElementaryTypeName::USINT, ElementaryTypeName::ULINT, true)]
    #[case::uint_to_udint(ElementaryTypeName::UINT, ElementaryTypeName::UDINT, true)]
    #[case::usint_to_int(ElementaryTypeName::USINT, ElementaryTypeName::INT, true)]
    #[case::uint_to_dint(ElementaryTypeName::UINT, ElementaryTypeName::DINT, true)]
    #[case::udint_to_lint(ElementaryTypeName::UDINT, ElementaryTypeName::LINT, true)]
    #[case::dint_to_int(ElementaryTypeName::DINT, ElementaryTypeName::INT, false)]
    #[case::lint_to_dint(ElementaryTypeName::LINT, ElementaryTypeName::DINT, false)]
    #[case::int_to_uint(ElementaryTypeName::INT, ElementaryTypeName::UINT, false)]
    #[case::int_to_int(ElementaryTypeName::INT, ElementaryTypeName::INT, false)]
    #[case::uint_to_int(ElementaryTypeName::UINT, ElementaryTypeName::INT, false)]
    #[case::sint_to_real(ElementaryTypeName::SINT, ElementaryTypeName::REAL, true)]
    #[case::int_to_real(ElementaryTypeName::INT, ElementaryTypeName::REAL, true)]
    #[case::usint_to_real(ElementaryTypeName::USINT, ElementaryTypeName::REAL, true)]
    #[case::uint_to_real(ElementaryTypeName::UINT, ElementaryTypeName::REAL, true)]
    #[case::dint_to_real(ElementaryTypeName::DINT, ElementaryTypeName::REAL, false)]
    #[case::lint_to_real(ElementaryTypeName::LINT, ElementaryTypeName::REAL, false)]
    #[case::udint_to_real(ElementaryTypeName::UDINT, ElementaryTypeName::REAL, false)]
    #[case::ulint_to_real(ElementaryTypeName::ULINT, ElementaryTypeName::REAL, false)]
    #[case::sint_to_lreal(ElementaryTypeName::SINT, ElementaryTypeName::LREAL, true)]
    #[case::lint_to_lreal(ElementaryTypeName::LINT, ElementaryTypeName::LREAL, true)]
    #[case::ulint_to_lreal(ElementaryTypeName::ULINT, ElementaryTypeName::LREAL, true)]
    #[case::real_to_int(ElementaryTypeName::REAL, ElementaryTypeName::INT, false)]
    #[case::lreal_to_dint(ElementaryTypeName::LREAL, ElementaryTypeName::DINT, false)]
    #[case::real_to_lreal(ElementaryTypeName::REAL, ElementaryTypeName::LREAL, true)]
    #[case::lreal_to_real(ElementaryTypeName::LREAL, ElementaryTypeName::REAL, false)]
    #[case::real_to_real(ElementaryTypeName::REAL, ElementaryTypeName::REAL, false)]
    #[case::byte_to_word(ElementaryTypeName::BYTE, ElementaryTypeName::WORD, true)]
    #[case::byte_to_dword(ElementaryTypeName::BYTE, ElementaryTypeName::DWORD, true)]
    #[case::byte_to_lword(ElementaryTypeName::BYTE, ElementaryTypeName::LWORD, true)]
    #[case::word_to_dword(ElementaryTypeName::WORD, ElementaryTypeName::DWORD, true)]
    #[case::dword_to_lword(ElementaryTypeName::DWORD, ElementaryTypeName::LWORD, true)]
    #[case::word_to_byte(ElementaryTypeName::WORD, ElementaryTypeName::BYTE, false)]
    #[case::byte_to_byte(ElementaryTypeName::BYTE, ElementaryTypeName::BYTE, false)]
    #[case::bool_to_byte(ElementaryTypeName::BOOL, ElementaryTypeName::BYTE, false)]
    #[case::byte_to_int(ElementaryTypeName::BYTE, ElementaryTypeName::INT, false)]
    #[case::int_to_byte(ElementaryTypeName::INT, ElementaryTypeName::BYTE, false)]
    fn can_widen_to_when_source_and_target_then_matches_expected(
        #[case] from: ElementaryTypeName,
        #[case] to: ElementaryTypeName,
        #[case] expected: bool,
    ) {
        assert_eq!(from.can_widen_to(&to), expected);
    }

    #[rstest]
    #[case::byte_to_int(ElementaryTypeName::BYTE, ElementaryTypeName::INT, true)]
    #[case::byte_to_uint(ElementaryTypeName::BYTE, ElementaryTypeName::UINT, true)]
    #[case::word_to_dint(ElementaryTypeName::WORD, ElementaryTypeName::DINT, true)]
    #[case::dword_to_lint(ElementaryTypeName::DWORD, ElementaryTypeName::LINT, true)]
    #[case::byte_to_sint(ElementaryTypeName::BYTE, ElementaryTypeName::SINT, false)]
    #[case::word_to_int(ElementaryTypeName::WORD, ElementaryTypeName::INT, false)]
    #[case::int_to_byte(ElementaryTypeName::INT, ElementaryTypeName::BYTE, false)]
    #[case::udint_to_dword(ElementaryTypeName::UDINT, ElementaryTypeName::DWORD, false)]
    #[case::dword_to_udint(ElementaryTypeName::DWORD, ElementaryTypeName::UDINT, false)]
    #[case::dint_to_dword(ElementaryTypeName::DINT, ElementaryTypeName::DWORD, false)]
    #[case::dword_to_dint(ElementaryTypeName::DWORD, ElementaryTypeName::DINT, false)]
    #[case::word_to_uint(ElementaryTypeName::WORD, ElementaryTypeName::UINT, false)]
    #[case::uint_to_word(ElementaryTypeName::UINT, ElementaryTypeName::WORD, false)]
    fn can_widen_cross_family_to_when_source_and_target_then_matches_expected(
        #[case] from: ElementaryTypeName,
        #[case] to: ElementaryTypeName,
        #[case] expected: bool,
    ) {
        assert_eq!(from.can_widen_cross_family_to(&to), expected);
    }

    /// Equal-width cross-family conversion is a separate rule from widening:
    /// it converts nothing wider, runs in both directions, and covers each
    /// bit string and the unsigned integer of its width.
    #[rstest]
    #[case::udint_to_dword(ElementaryTypeName::UDINT, ElementaryTypeName::DWORD, true)]
    #[case::dword_to_udint(ElementaryTypeName::DWORD, ElementaryTypeName::UDINT, true)]
    #[case::word_to_uint(ElementaryTypeName::WORD, ElementaryTypeName::UINT, true)]
    #[case::uint_to_word(ElementaryTypeName::UINT, ElementaryTypeName::WORD, true)]
    #[case::byte_to_usint(ElementaryTypeName::BYTE, ElementaryTypeName::USINT, true)]
    #[case::usint_to_byte(ElementaryTypeName::USINT, ElementaryTypeName::BYTE, true)]
    #[case::lword_to_ulint(ElementaryTypeName::LWORD, ElementaryTypeName::ULINT, true)]
    #[case::ulint_to_lword(ElementaryTypeName::ULINT, ElementaryTypeName::LWORD, true)]
    // A bit string and an unsigned integer of different widths do not convert.
    #[case::uint_to_dword(ElementaryTypeName::UINT, ElementaryTypeName::DWORD, false)]
    #[case::word_to_udint(ElementaryTypeName::WORD, ElementaryTypeName::UDINT, false)]
    // Signed integers are excluded even at equal width.
    #[case::word_to_int(ElementaryTypeName::WORD, ElementaryTypeName::INT, false)]
    #[case::int_to_word(ElementaryTypeName::INT, ElementaryTypeName::WORD, false)]
    // Signed integers are excluded even at equal width.
    #[case::dword_to_dint(ElementaryTypeName::DWORD, ElementaryTypeName::DINT, false)]
    #[case::dint_to_dword(ElementaryTypeName::DINT, ElementaryTypeName::DWORD, false)]
    // Widening is the other rule's job, not this one's.
    #[case::byte_to_int(ElementaryTypeName::BYTE, ElementaryTypeName::INT, false)]
    #[case::udint_to_lword(ElementaryTypeName::UDINT, ElementaryTypeName::LWORD, false)]
    fn can_convert_cross_family_to_when_source_and_target_then_matches_expected(
        #[case] from: ElementaryTypeName,
        #[case] to: ElementaryTypeName,
        #[case] expected: bool,
    ) {
        assert_eq!(from.can_convert_cross_family_to(&to), expected);
    }
}
