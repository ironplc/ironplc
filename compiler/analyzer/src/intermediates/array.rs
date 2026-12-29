//! Array type processing
//!
//! This module handles creating array types from array specifications,
//! including validation of array bounds and element types.

use crate::semantic_type::{ArrayDimension, SemanticType};
use crate::type_environment::{TypeAttributes, TypeEnvironment};

use ironplc_dsl::common::*;
use ironplc_dsl::core::Located;
use ironplc_dsl::diagnostic::*;
use ironplc_problems::Problem;

use super::{string, subrange, TypeResolution};

/// Try to create the semantic type information from the array specification.
pub fn try_from(
    node_name: &TypeName,
    spec: &ArraySpecificationKind,
    type_environment: &TypeEnvironment,
) -> Result<TypeResolution, Diagnostic> {
    match spec {
        SpecificationKind::Inline(array_subranges) => {
            // Array with explicit subranges: MY_ARRAY : ARRAY [1..10, 1..5] OF INT;
            let element_repr = element_type(node_name, array_subranges, type_environment)?;

            // Wrap in Reference if the element type is a reference
            // (REF_TO or REFERENCE TO — the surface syntax is immaterial here).
            let resolved_element_type = if array_subranges.ref_to.is_some() {
                SemanticType::Reference {
                    target_type: Box::new(element_repr),
                }
            } else {
                element_repr
            };

            let element_type = Box::new(resolved_element_type);
            let representation = match &array_subranges.bounds {
                ArrayBounds::Fixed(ranges) => SemanticType::Array {
                    element_type,
                    dimensions: fixed_dimensions(ranges, node_name)?,
                },
                ArrayBounds::Variable(stars) => SemanticType::VariableLengthArray {
                    element_type,
                    dimensions: stars.len(),
                },
            };

            Ok(TypeResolution::Type(TypeAttributes::new(representation)))
        }
        SpecificationKind::Named(base_type_name) => {
            // Array type alias: MY_ARRAY : OTHER_ARRAY;
            if type_environment.get(base_type_name).is_none() {
                return Err(Diagnostic::problem(
                    Problem::ParentTypeNotDeclared,
                    Label::span(node_name.span(), "Array alias"),
                )
                .with_secondary(Label::span(base_type_name.span(), "Base type")));
            }

            Ok(TypeResolution::Alias(base_type_name.clone()))
        }
    }
}

/// The bounds `ranges` states for each dimension of the array `node_name`.
fn fixed_dimensions(
    ranges: &[Subrange],
    node_name: &TypeName,
) -> Result<Vec<ArrayDimension>, Diagnostic> {
    validate_array_bounds(ranges, node_name)?;
    ranges
        .iter()
        .map(|range| {
            let start = resolve_signed_integer_ref(&range.start, node_name)?;
            let end = resolve_signed_integer_ref(&range.end, node_name)?;
            Ok(ArrayDimension {
                lower: signed_integer_to_i32(start)?,
                upper: signed_integer_to_i32(end)?,
            })
        })
        .collect()
}

/// The representation of the element type of an inline array, without any
/// `REF_TO` wrapper.
///
/// A named element type must be declared in `type_environment`; when it is
/// not, the diagnostic is P2013 with `node_name` (the declaration that owns
/// the array) as its primary label. A subrange spelled in place is the
/// subrange a variable declared with it has.
pub fn element_type(
    node_name: &TypeName,
    array_subranges: &ArraySubranges,
    type_environment: &TypeEnvironment,
) -> Result<SemanticType, Diagnostic> {
    Ok(match &array_subranges.type_name {
        ArrayElementType::String(spec) | ArrayElementType::WString(spec) => {
            string::from_spec(spec).representation
        }
        ArrayElementType::Subrange(spec) => {
            subrange::from_inline(node_name, spec, type_environment)?.representation
        }
        ArrayElementType::Named(element_type_name) => type_environment
            .get(element_type_name)
            .ok_or_else(|| {
                Diagnostic::problem(
                    Problem::ArrayElementTypeNotDeclared,
                    Label::span(node_name.span(), "Array declaration"),
                )
                .with_secondary(Label::span(element_type_name.span(), "Element type"))
            })?
            .representation
            .clone(),
    })
}

/// Resolves a `SignedIntegerRef` to a `SignedInteger` reference.
///
/// `xform_resolve_constant_expressions` replaces every constant it can. One
/// that remains here did not resolve.
fn resolve_signed_integer_ref<'a>(
    sir: &'a SignedIntegerRef,
    context: &TypeName,
) -> Result<&'a SignedInteger, Diagnostic> {
    sir.as_signed_integer().ok_or_else(|| {
        // The name of an array declared in place has no location of its own.
        let span = match sir {
            SignedIntegerRef::Constant(constant) => constant.span(),
            SignedIntegerRef::Expression(expr) => expr.span(),
            SignedIntegerRef::Literal(_) | SignedIntegerRef::Typed(_) => context.span(),
        };
        Diagnostic::problem(
            Problem::ArrayDimensionInvalid,
            Label::span(span, "Array dimension contains unresolved constant"),
        )
    })
}

/// Converts a SignedInteger to an i32 value.
fn signed_integer_to_i32(si: &SignedInteger) -> Result<i32, Diagnostic> {
    let magnitude = si.value.value;
    if si.is_neg {
        let neg = -(magnitude as i128);
        if neg < i32::MIN as i128 {
            return Err(Diagnostic::problem(
                Problem::ArrayDimensionInvalid,
                Label::span(si.value.span(), "Value out of i32 range"),
            ));
        }
        Ok(neg as i32)
    } else {
        if magnitude > i32::MAX as u128 {
            return Err(Diagnostic::problem(
                Problem::ArrayDimensionInvalid,
                Label::span(si.value.span(), "Value out of i32 range"),
            ));
        }
        Ok(magnitude as i32)
    }
}

/// Validates that array bounds are valid (min <= max for each dimension)
pub fn validate_array_bounds(ranges: &[Subrange], type_name: &TypeName) -> Result<(), Diagnostic> {
    if ranges.is_empty() {
        return Err(Diagnostic::problem(
            Problem::ArrayDimensionEmpty,
            Label::span(type_name.span(), "Array declaration"),
        ));
    }

    for range in ranges.iter() {
        let start = resolve_signed_integer_ref(&range.start, type_name)?;
        let end = resolve_signed_integer_ref(&range.end, type_name)?;

        let min_value = if start.is_neg {
            -(start.value.value as i128)
        } else {
            start.value.value as i128
        };
        let max_value = if end.is_neg {
            -(end.value.value as i128)
        } else {
            end.value.value as i128
        };

        if min_value > max_value {
            return Err(Diagnostic::problem(
                Problem::ArrayDimensionInvalid,
                Label::span(type_name.span(), "Array declaration"),
            )
            .with_secondary(Label::span(
                start.value.span(),
                format!("Minimum value: {}", min_value),
            ))
            .with_secondary(Label::span(
                end.value.span(),
                format!("Maximum value: {}", max_value),
            )));
        }

        // Check for reasonable array size limits to prevent overflow
        let dimension_size = (max_value - min_value + 1) as u64;
        if dimension_size > u32::MAX as u64 {
            return Err(Diagnostic::problem(
                Problem::ArraySizeOverflow,
                Label::span(type_name.span(), "Array declaration"),
            )
            .with_secondary(Label::span(start.value.span(), "Dimension start"))
            .with_secondary(Label::span(end.value.span(), "Dimension end")));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic_type::{ByteSized, SemanticType};
    use crate::type_environment::TypeEnvironmentBuilder;
    use ironplc_container::CharWidth;
    use ironplc_dsl::common::TypeName;
    use ironplc_dsl::core::SourceSpan;
    use ironplc_test::{cast, cast_struct};

    /// Helper to create a `SignedIntegerRef::Literal` for tests.
    fn literal(value: u128, is_neg: bool) -> SignedIntegerRef {
        SignedIntegerRef::Literal(SignedInteger {
            value: Integer {
                span: SourceSpan::default(),
                value,
            },
            is_neg,
        })
    }

    #[test]
    fn validate_array_bounds_with_valid_ranges_then_succeeds() {
        let ranges = vec![
            Subrange {
                start: literal(1, false),
                end: literal(10, false),
            },
            Subrange {
                start: literal(1, false),
                end: literal(5, false),
            },
        ];

        let result = validate_array_bounds(&ranges, &TypeName::from("TEST_ARRAY"));
        assert!(result.is_ok());
    }

    #[test]
    fn validate_array_bounds_with_empty_ranges_then_error() {
        let ranges = vec![];
        let result = validate_array_bounds(&ranges, &TypeName::from("TEST_ARRAY"));
        assert!(result.is_err());
    }

    #[test]
    fn validate_array_bounds_with_invalid_range_then_error() {
        let ranges = vec![Subrange {
            start: literal(10, false),
            end: literal(1, false),
        }];

        let result = validate_array_bounds(&ranges, &TypeName::from("TEST_ARRAY"));
        assert!(result.is_err());
    }

    #[test]
    fn validate_array_bounds_with_negative_ranges_then_succeeds() {
        let ranges = vec![Subrange {
            start: literal(5, true), // -5
            end: literal(5, false),  // 5
        }];

        let result = validate_array_bounds(&ranges, &TypeName::from("TEST_ARRAY"));
        assert!(result.is_ok());
    }

    #[test]
    fn array_total_elements_with_single_dimension_then_correct_size() {
        let array = SemanticType::Array {
            element_type: Box::new(SemanticType::Int {
                size: ByteSized::B16,
            }),
            dimensions: vec![ArrayDimension {
                lower: 1,
                upper: 10,
            }],
        };
        assert_eq!(array.array_total_elements(), Some(10));
    }

    #[test]
    fn array_total_elements_with_multiple_dimensions_then_correct_size() {
        let array = SemanticType::Array {
            element_type: Box::new(SemanticType::Int {
                size: ByteSized::B16,
            }),
            dimensions: vec![
                ArrayDimension {
                    lower: 1,
                    upper: 10,
                },
                ArrayDimension { lower: 1, upper: 5 },
            ],
        };
        assert_eq!(array.array_total_elements(), Some(50)); // 10 * 5
    }

    #[test]
    fn array_total_elements_with_negative_ranges_then_correct_size() {
        let array = SemanticType::Array {
            element_type: Box::new(SemanticType::Int {
                size: ByteSized::B16,
            }),
            dimensions: vec![ArrayDimension {
                lower: -5,
                upper: 5,
            }],
        };
        assert_eq!(array.array_total_elements(), Some(11)); // -5 to 5 inclusive = 11 elements
    }

    #[test]
    fn try_from_with_subranges_specification_then_creates_array_type() {
        let env = TypeEnvironmentBuilder::new()
            .with_elementary_types()
            .build()
            .unwrap();

        let array_subranges = ArraySubranges {
            bounds: ArrayBounds::Fixed(vec![Subrange {
                start: literal(1, false),
                end: literal(10, false),
            }]),
            type_name: ArrayElementType::Named(TypeName::from("int")),
            ref_to: None,
        };

        let spec = SpecificationKind::Inline(array_subranges);
        let result = try_from(&TypeName::from("MY_ARRAY"), &spec, &env).unwrap();

        let attrs = cast!(result, TypeResolution::Type);

        let (element_type, dimensions) = cast_struct!(
            attrs.representation,
            SemanticType::Array {
                element_type,
                dimensions
            }
        );
        assert_eq!(
            *element_type,
            SemanticType::Int {
                size: ByteSized::B16
            }
        );
        assert_eq!(dimensions.len(), 1);
        assert_eq!(dimensions[0].lower, 1);
        assert_eq!(dimensions[0].upper, 10);
    }

    #[test]
    fn try_from_with_type_alias_then_creates_alias() {
        let mut env = TypeEnvironment::new();

        // First create a base array type
        env.insert_type(
            &TypeName::from("BASE_ARRAY"),
            TypeAttributes::new(SemanticType::Array {
                element_type: Box::new(SemanticType::Int {
                    size: ByteSized::B16,
                }),
                dimensions: vec![ArrayDimension {
                    lower: 1,
                    upper: 10,
                }],
            }),
        );

        let spec = SpecificationKind::Named(TypeName::from("BASE_ARRAY"));
        let result = try_from(&TypeName::from("ALIAS_ARRAY"), &spec, &env).unwrap();

        let base_name = cast!(result, TypeResolution::Alias);
        assert_eq!(base_name, TypeName::from("BASE_ARRAY"));
    }

    #[test]
    fn try_from_with_missing_element_type_then_error() {
        let env = TypeEnvironment::new(); // Empty environment

        let array_subranges = ArraySubranges {
            bounds: ArrayBounds::Fixed(vec![Subrange {
                start: literal(1, false),
                end: literal(10, false),
            }]),
            type_name: ArrayElementType::Named(TypeName::from("MISSING_TYPE")),
            ref_to: None,
        };

        let spec = SpecificationKind::Inline(array_subranges);
        let result = try_from(&TypeName::from("MY_ARRAY"), &spec, &env);
        assert!(result.is_err());
        let error = result.unwrap_err();
        assert_eq!(Problem::ArrayElementTypeNotDeclared.code(), error.code);
    }

    #[test]
    fn try_from_with_missing_base_array_type_then_error() {
        let env = TypeEnvironment::new(); // Empty environment

        let spec = SpecificationKind::Named(TypeName::from("MISSING_ARRAY"));
        let result = try_from(&TypeName::from("ALIAS_ARRAY"), &spec, &env);
        assert!(result.is_err());
        let error = result.unwrap_err();
        assert_eq!(Problem::ParentTypeNotDeclared.code(), error.code);
    }

    #[test]
    fn try_from_with_multidimensional_array_then_creates_correct_size() {
        let env = TypeEnvironmentBuilder::new()
            .with_elementary_types()
            .build()
            .unwrap();

        let array_subranges = ArraySubranges {
            bounds: ArrayBounds::Fixed(vec![
                Subrange {
                    start: literal(1, false),
                    end: literal(3, false),
                },
                Subrange {
                    start: literal(1, false),
                    end: literal(4, false),
                },
            ]),
            type_name: ArrayElementType::Named(TypeName::from("bool")),
            ref_to: None,
        };

        let spec = SpecificationKind::Inline(array_subranges);
        let result = try_from(&TypeName::from("MATRIX"), &spec, &env).unwrap();

        let attrs = cast!(result, TypeResolution::Type);

        // Check total elements before destructuring
        assert_eq!(attrs.representation.array_total_elements(), Some(12)); // 3 * 4

        let (element_type, dimensions) = cast_struct!(
            attrs.representation,
            SemanticType::Array {
                element_type,
                dimensions
            }
        );
        assert_eq!(*element_type, SemanticType::Bool);
        assert_eq!(dimensions.len(), 2);
        assert_eq!(dimensions[0].lower, 1);
        assert_eq!(dimensions[0].upper, 3);
        assert_eq!(dimensions[1].lower, 1);
        assert_eq!(dimensions[1].upper, 4);
    }

    #[test]
    fn try_from_when_array_of_ref_to_then_element_type_is_reference() {
        let env = TypeEnvironmentBuilder::new()
            .with_elementary_types()
            .build()
            .unwrap();

        let array_subranges = ArraySubranges {
            bounds: ArrayBounds::Fixed(vec![Subrange {
                start: literal(0, false),
                end: literal(3, false),
            }]),
            type_name: ArrayElementType::Named(TypeName::from("byte")),
            ref_to: Some(RefSyntax::RefTo),
        };

        let spec = SpecificationKind::Inline(array_subranges);
        let result = try_from(&TypeName::from("MY_REF_ARRAY"), &spec, &env).unwrap();

        let attrs = cast!(result, TypeResolution::Type);

        let (element_type, dimensions) = cast_struct!(
            attrs.representation,
            SemanticType::Array {
                element_type,
                dimensions
            }
        );
        assert!(element_type.is_reference());
        assert_eq!(
            element_type.referenced_type().unwrap(),
            &SemanticType::Bytes {
                size: ByteSized::B8
            }
        );
        assert_eq!(dimensions.len(), 1);
        assert_eq!(dimensions[0].lower, 0);
        assert_eq!(dimensions[0].upper, 3);
    }

    #[test]
    fn try_from_when_array_of_sized_string_then_element_type_has_max_len() {
        let env = TypeEnvironmentBuilder::new()
            .with_elementary_types()
            .build()
            .unwrap();

        let array_subranges = ArraySubranges {
            bounds: ArrayBounds::Fixed(vec![Subrange {
                start: literal(1, false),
                end: literal(3, false),
            }]),
            type_name: ArrayElementType::String(StringSpecification {
                width: StringType::String,
                length: Some(IntegerRef::Literal(Integer {
                    span: SourceSpan::default(),
                    value: 10,
                })),
                keyword_span: SourceSpan::default(),
            }),
            ref_to: None,
        };

        let spec = SpecificationKind::Inline(array_subranges);
        let result = try_from(&TypeName::from("MY_ARRAY"), &spec, &env);
        assert!(result.is_ok());

        let attrs = match result.unwrap() {
            TypeResolution::Type(attrs) => attrs,
            _ => unreachable!("Expected Type result"),
        };

        if let SemanticType::Array {
            element_type,
            dimensions,
        } = attrs.representation
        {
            assert_eq!(
                *element_type,
                SemanticType::String {
                    max_len: Some(10),
                    char_width: CharWidth::Narrow,
                }
            );
            assert_eq!(dimensions.len(), 1);
            assert_eq!(dimensions[0].lower, 1);
            assert_eq!(dimensions[0].upper, 3);
        } else {
            unreachable!("Expected Array type");
        }
    }

    #[test]
    fn try_from_when_array_of_unsized_string_then_element_type_has_no_max_len() {
        let env = TypeEnvironmentBuilder::new()
            .with_elementary_types()
            .build()
            .unwrap();

        let array_subranges = ArraySubranges {
            bounds: ArrayBounds::Fixed(vec![Subrange {
                start: literal(1, false),
                end: literal(3, false),
            }]),
            type_name: ArrayElementType::String(StringSpecification {
                width: StringType::String,
                length: None,
                keyword_span: SourceSpan::default(),
            }),
            ref_to: None,
        };

        let spec = SpecificationKind::Inline(array_subranges);
        let result = try_from(&TypeName::from("MY_ARRAY"), &spec, &env);
        assert!(result.is_ok());

        let attrs = match result.unwrap() {
            TypeResolution::Type(attrs) => attrs,
            _ => unreachable!("Expected Type result"),
        };

        if let SemanticType::Array {
            element_type,
            dimensions,
        } = attrs.representation
        {
            assert_eq!(
                *element_type,
                SemanticType::String {
                    max_len: None,
                    char_width: CharWidth::Narrow,
                }
            );
            assert_eq!(dimensions.len(), 1);
        } else {
            unreachable!("Expected Array type");
        }
    }
}
