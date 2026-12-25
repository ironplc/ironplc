//! The scalar values a declaration can start with: a constant converted to
//! the type of the place it initializes, an enumerated value, and the
//! implicit default of a scalar type.
//!
//! A value is a literal of the kind its type stores (see
//! [`Value::Constant`]): an integer literal that initializes a `REAL` is
//! rewritten as a real literal, and one that initializes a `BOOL` as `TRUE`
//! or `FALSE`, keeping the span the program wrote it at.
//!
//! Each conversion answers `None` for a value the place cannot hold -- a
//! real literal for an `INT`, `300` for a `SINT`, a member of another
//! enumeration. A semantic rule reports every one of those, so the
//! declaration is simply left as written rather than given a wrong value.

use ironplc_dsl::common::{
    Boolean, BooleanLiteral, ConstantKind, EnumeratedValue, Integer, IntegerLiteral, RealLiteral,
    SignedInteger,
};
use ironplc_dsl::core::SourceSpan;
use ironplc_dsl::time::{
    DateAndTimeLiteral, DateLiteral, DurationLiteral, TemporalWidth, TimeOfDayLiteral,
};

use super::value::Value;
use crate::constant_value;
use crate::semantic_type::{ByteSized, SemanticType};

/// The value a scalar of `representation` starts with when nothing
/// declares one: `FALSE`, zero, an enumeration's default member, or a
/// subrange's lower bound, with a synthesized span. `None` for a type that
/// is not a scalar.
pub(super) fn implicit_default(representation: &SemanticType) -> Option<Value> {
    let span = SourceSpan::synthesized();
    let constant = match representation {
        SemanticType::Bool => ConstantKind::Boolean(BooleanLiteral {
            value: Boolean::False,
            span,
        }),
        SemanticType::Int { .. } | SemanticType::UInt { .. } | SemanticType::Bytes { .. } => {
            integer(0, span)
        }
        SemanticType::Subrange { min_value, .. } => integer(*min_value, span),
        SemanticType::Real { .. } => ConstantKind::RealLiteral(RealLiteral {
            value: 0.0,
            data_type: None,
            span,
        }),
        SemanticType::Time { size } => {
            ConstantKind::Duration(DurationLiteral::zero(span).with_width(width(size)))
        }
        SemanticType::TimeOfDay { size } => {
            ConstantKind::TimeOfDay(TimeOfDayLiteral::midnight().with_width(width(size)))
                .with_span(span)
        }
        SemanticType::Date { size } => {
            ConstantKind::Date(DateLiteral::epoch().with_width(width(size))).with_span(span)
        }
        SemanticType::DateAndTime { size } => {
            ConstantKind::DateAndTime(DateAndTimeLiteral::epoch().with_width(width(size)))
                .with_span(span)
        }
        SemanticType::Enumeration { members, .. } => {
            let member = members.default_member()?;
            return Some(Value::Enumerated(EnumeratedValue {
                type_name: None,
                value: member.name.clone().with_position(span),
                dotted: false,
                explicit_value: None,
            }));
        }
        _ => return None,
    };
    Some(Value::Constant(constant))
}

/// `constant` as a value of `representation`, the type of the place it
/// initializes.
pub(super) fn from_constant(
    constant: &ConstantKind,
    representation: &SemanticType,
) -> Option<Value> {
    constant_value::of(constant, representation)
        .ok()
        .map(Value::Constant)
}

/// `value` as a value of the enumeration `representation`, when it is one
/// of its members.
pub(super) fn from_enumerated_value(
    value: &EnumeratedValue,
    representation: &SemanticType,
) -> Option<Value> {
    representation
        .enumeration_members()?
        .contains(&value.value)
        .then(|| Value::Enumerated(value.clone()))
}

/// The member of a temporal family a type of `size` is.
fn width(size: &ByteSized) -> TemporalWidth {
    match size {
        ByteSized::B64 => TemporalWidth::Long,
        _ => TemporalWidth::Short,
    }
}

/// The integer literal `value`, at `span`.
fn integer(value: i128, span: SourceSpan) -> ConstantKind {
    ConstantKind::IntegerLiteral(IntegerLiteral {
        value: SignedInteger {
            value: Integer {
                span,
                value: value.unsigned_abs(),
            },
            is_neg: value < 0,
        },
        data_type: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_dsl::core::Located;

    #[test]
    fn implicit_default_when_subrange_then_synthesized_lower_bound() {
        let subrange = SemanticType::Subrange {
            base_type: Box::new(SemanticType::Int {
                size: ByteSized::B32,
            }),
            min_value: -10,
            max_value: 100,
        };

        let value = implicit_default(&subrange);

        let Some(Value::Constant(constant @ ConstantKind::IntegerLiteral(literal))) = &value else {
            panic!("expected an integer literal, got {value:?}");
        };
        assert_eq!(i128::try_from(literal.value.clone()).ok(), Some(-10));
        assert!(constant.span().is_synthesized());
    }
}
