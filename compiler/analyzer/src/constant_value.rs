//! What a constant is as a value of a type.
//!
//! Several passes and rules ask whether a constant can be stored somewhere: a
//! rule reports one of the wrong kind, another reports one the type cannot
//! hold, and the resolver of initial values writes it as the literal the type
//! stores. [`of`] is the one answer they read, so that a literal one of them
//! accepts is never one another leaves without a value.
//!
//! The answer is about the value and not about how it was written: a type
//! prefix (`INT#5`) names the literal's own type, which is judged on its own.
//! Whether an *expression* may be used where a type is required is another
//! question, which [`crate::value_type`] answers from the expression's type.

use ironplc_dsl::common::{Boolean, BooleanLiteral, ConstantKind, IntegerLiteral, RealLiteral};
use ironplc_dsl::core::Located;

use crate::semantic_type::{ByteSized, SemanticType};
use crate::value_range;

/// Why a constant is not a value of a type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum NotAValue {
    /// The type holds no constant of this kind: a real literal for an `INT`,
    /// or any constant for a structure.
    OtherKind,
    /// The type holds constants of this kind, but not this one: `300` for a
    /// `SINT`, or `2` for a `BOOL`.
    OutOfRange,
}

/// `constant` as the literal `representation` stores, at the position the
/// program wrote it: an integer literal for a `REAL` is a real literal, and
/// one for a `BOOL` is `TRUE` or `FALSE`.
pub(crate) fn of(
    constant: &ConstantKind,
    representation: &SemanticType,
) -> Result<ConstantKind, NotAValue> {
    match (representation, constant) {
        (SemanticType::Bool, ConstantKind::Boolean(_))
        | (SemanticType::String { .. }, ConstantKind::CharacterString(_))
        | (SemanticType::Real { .. }, ConstantKind::RealLiteral(_)) => Ok(constant.clone()),
        (SemanticType::Bool, ConstantKind::IntegerLiteral(literal)) => {
            Ok(ConstantKind::Boolean(BooleanLiteral {
                value: boolean(literal)?,
                span: constant.span(),
            }))
        }
        (SemanticType::Real { size }, ConstantKind::IntegerLiteral(literal)) => {
            Ok(ConstantKind::RealLiteral(RealLiteral {
                value: real(literal, size)?,
                data_type: None,
                span: constant.span(),
            }))
        }
        (
            SemanticType::Int { .. }
            | SemanticType::UInt { .. }
            | SemanticType::Bytes { .. }
            | SemanticType::Subrange { .. },
            ConstantKind::IntegerLiteral(_) | ConstantKind::BitStringLiteral(_),
        ) => {
            let (minimum, maximum) = value_range::of(representation).ok_or(NotAValue::OtherKind)?;
            let value = integer(constant).ok_or(NotAValue::OutOfRange)?;
            in_range(constant, (minimum..=maximum).contains(&value))
        }
        // A duration can be negative (ADR-0021); the calendar types count up
        // from their epoch (ADR-0025).
        (SemanticType::Time { size }, ConstantKind::Duration(literal)) => in_range(
            constant,
            counted(literal.interval.whole_milliseconds(), size, true),
        ),
        (SemanticType::TimeOfDay { size }, ConstantKind::TimeOfDay(literal)) => in_range(
            constant,
            counted(i128::from(literal.whole_milliseconds()), size, false),
        ),
        (SemanticType::Date { size }, ConstantKind::Date(literal)) => in_range(
            constant,
            counted(i128::from(literal.seconds_since_epoch()), size, false),
        ),
        (SemanticType::DateAndTime { size }, ConstantKind::DateAndTime(literal)) => in_range(
            constant,
            counted(i128::from(literal.seconds_since_epoch()), size, false),
        ),
        _ => Err(NotAValue::OtherKind),
    }
}

/// `constant` when `holds`, whether the type holds its value.
fn in_range(constant: &ConstantKind, holds: bool) -> Result<ConstantKind, NotAValue> {
    if holds {
        Ok(constant.clone())
    } else {
        Err(NotAValue::OutOfRange)
    }
}

/// The value of an integer or bit-string literal, or `None` when it is
/// beyond every type.
fn integer(constant: &ConstantKind) -> Option<i128> {
    match constant {
        ConstantKind::IntegerLiteral(literal) => i128::try_from(literal.value.clone()).ok(),
        ConstantKind::BitStringLiteral(literal) => i128::try_from(literal.value.value).ok(),
        _ => None,
    }
}

/// The Boolean value an integer literal represents: IEC 61131-3 represents
/// Boolean data by 0 and 1 as well as by `FALSE` and `TRUE`
/// (IEC 61131-3:2003 §2.2.1, ADR-0083).
fn boolean(literal: &IntegerLiteral) -> Result<Boolean, NotAValue> {
    match i128::try_from(literal.value.clone()) {
        Ok(0) => Ok(Boolean::False),
        Ok(1) => Ok(Boolean::True),
        _ => Err(NotAValue::OutOfRange),
    }
}

/// The real value of an integer literal, converted straight to the width it
/// is stored at, so that a `REAL` is rounded once rather than through an
/// `LREAL`.
fn real(literal: &IntegerLiteral, size: &ByteSized) -> Result<f64, NotAValue> {
    let integer = i128::try_from(literal.value.clone()).map_err(|_| NotAValue::OutOfRange)?;
    Ok(match size {
        ByteSized::B64 => integer as f64,
        _ => f64::from(integer as f32),
    })
}

/// Whether a time-like type of `size` holds `count`.
fn counted(count: i128, size: &ByteSized, signed: bool) -> bool {
    value_range::fits(count, u32::from(size.bits()), signed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_dsl::common::SignedInteger;
    use ironplc_dsl::core::SourceSpan;
    use rstest::rstest;

    const BEYOND_EVERY_TYPE: &str = "340282366920938463463374607431768211455";

    fn integer_literal(text: &str) -> ConstantKind {
        ConstantKind::IntegerLiteral(IntegerLiteral {
            value: SignedInteger::new(text, SourceSpan::range(3, 4)).unwrap(),
            data_type: None,
        })
    }

    fn real_literal(value: f64) -> ConstantKind {
        ConstantKind::RealLiteral(RealLiteral {
            value,
            data_type: None,
            span: SourceSpan::range(3, 4),
        })
    }

    fn boolean_literal(value: Boolean) -> ConstantKind {
        ConstantKind::Boolean(BooleanLiteral {
            value,
            span: SourceSpan::range(3, 4),
        })
    }

    const SINT: SemanticType = SemanticType::Int {
        size: ByteSized::B8,
    };
    const BYTE: SemanticType = SemanticType::Bytes {
        size: ByteSized::B8,
    };
    const REAL: SemanticType = SemanticType::Real {
        size: ByteSized::B32,
    };

    #[rstest]
    #[case::integer(integer_literal("-128"), SINT, integer_literal("-128"))]
    #[case::bit_string(integer_literal("255"), BYTE, integer_literal("255"))]
    #[case::integer_for_real(integer_literal("3"), REAL, real_literal(3.0))]
    #[case::real(real_literal(2.5), REAL, real_literal(2.5))]
    #[case::boolean(
        boolean_literal(Boolean::True),
        SemanticType::Bool,
        boolean_literal(Boolean::True)
    )]
    #[case::zero_for_bool(
        integer_literal("0"),
        SemanticType::Bool,
        boolean_literal(Boolean::False)
    )]
    #[case::one_for_bool(
        integer_literal("1"),
        SemanticType::Bool,
        boolean_literal(Boolean::True)
    )]
    fn of_when_type_holds_constant_then_literal_it_stores(
        #[case] constant: ConstantKind,
        #[case] representation: SemanticType,
        #[case] expected: ConstantKind,
    ) {
        assert_eq!(of(&constant, &representation), Ok(expected));
    }

    #[test]
    fn of_when_written_as_other_literal_then_same_span() {
        let value = of(&integer_literal("1"), &SemanticType::Bool).unwrap();

        assert_eq!((value.span().start, value.span().end), (3, 4));
    }

    #[rstest]
    #[case::above_maximum(integer_literal("300"), SINT)]
    #[case::below_minimum(integer_literal("-1"), BYTE)]
    #[case::beyond_every_type(integer_literal(BEYOND_EVERY_TYPE), SINT)]
    #[case::two_for_bool(integer_literal("2"), SemanticType::Bool)]
    #[case::minus_one_for_bool(integer_literal("-1"), SemanticType::Bool)]
    #[case::beyond_every_type_for_bool(integer_literal(BEYOND_EVERY_TYPE), SemanticType::Bool)]
    fn of_when_value_outside_type_then_out_of_range(
        #[case] constant: ConstantKind,
        #[case] representation: SemanticType,
    ) {
        assert_eq!(of(&constant, &representation), Err(NotAValue::OutOfRange));
    }

    #[rstest]
    #[case::real_for_integer(real_literal(2.5), SINT)]
    #[case::boolean_for_integer(boolean_literal(Boolean::True), SINT)]
    #[case::real_for_bool(real_literal(1.0), SemanticType::Bool)]
    fn of_when_type_holds_other_kind_then_other_kind(
        #[case] constant: ConstantKind,
        #[case] representation: SemanticType,
    ) {
        assert_eq!(of(&constant, &representation), Err(NotAValue::OtherKind));
    }
}
