//! Whether a reference may be bound to a variable.
//!
//! A reference names a whole variable, and an access through it reads or
//! writes that variable as the type the reference refers to. When the two
//! types are held differently the access gives another value than the
//! variable holds, or writes outside it: a `POINTER TO BYTE` bound to a
//! `STRING` reads the string's header and overwrites it. So a reference is
//! bound only to a variable that is held as the type it refers to is, in
//! every dialect and whichever flags are on
//! (`specs/design/implicit-conversions.md`, "References").

use ironplc_dsl::type_id::TypeId;

use crate::semantic_type::{ArrayDimension, ByteSized, SemanticType};
use crate::type_environment::TypeEnvironment;

/// Whether a reference of the type `reference` may be bound to a variable of
/// the type `variable`: to `x` in `r := REF(x)`.
pub(crate) fn binds(
    types: &TypeEnvironment,
    reference: TypeId,
    variable: TypeId,
    punning: bool,
) -> bool {
    match types.referenced_type(reference) {
        Some(viewed) => views(types, viewed, variable, punning),
        None => match (target(types, reference), representation(types, variable)) {
            (Some(viewed), Some(variable)) => held_alike(viewed, variable, Place::Variable),
            _ => true,
        },
    }
}

/// Whether a reference of the type `value` may be stored in a place of the
/// reference type `assigned`: what `value` refers to is a variable that
/// `assigned` may be bound to.
pub(crate) fn holds(
    types: &TypeEnvironment,
    assigned: TypeId,
    value: TypeId,
    punning: bool,
) -> bool {
    match (
        types.referenced_type(assigned),
        types.referenced_type(value),
    ) {
        (Some(viewed), Some(variable)) => views(types, viewed, variable, punning),
        _ => match (target(types, assigned), target(types, value)) {
            (Some(viewed), Some(variable)) => held_alike(viewed, variable, Place::Variable),
            _ => true,
        },
    }
}

/// Whether a reference to the type `viewed` may be bound to a variable of
/// the type `variable`.
///
/// It may when the two are the same type. Two types with different names
/// are different types, and only `punning` (`--allow-ref-type-punning`) lets
/// a reference view one as the other; a type spelled out in place has no
/// name to differ by. Either way the two must be held the same way
/// ([`held_alike`]). A type the environment does not know is reported where
/// it is named, so it is not judged here.
fn views(types: &TypeEnvironment, viewed: TypeId, variable: TypeId, punning: bool) -> bool {
    // Two types spelled out in place with the same shape are the same type,
    // which their names do not say: a `STRING[10]` is named `STRING`.
    if types.same_type(viewed, variable) {
        return true;
    }
    match same_named_type(types, viewed, variable) {
        Some(true) => true,
        Some(false) if !punning => false,
        _ => match (
            representation(types, viewed),
            representation(types, variable),
        ) {
            (Some(viewed), Some(variable)) => held_alike(viewed, variable, Place::Variable),
            _ => true,
        },
    }
}

fn representation(types: &TypeEnvironment, id: TypeId) -> Option<&SemanticType> {
    types
        .get_by_id(id)
        .map(|attributes| &attributes.representation)
}

/// What the reference type `reference` refers to, as its own representation
/// records it. It answers for a reference type that does not know its
/// target by id.
fn target(types: &TypeEnvironment, reference: TypeId) -> Option<&SemanticType> {
    representation(types, reference)?.referenced_type()
}

fn is_reference(types: &TypeEnvironment, id: TypeId) -> bool {
    representation(types, id).is_some_and(SemanticType::is_reference)
}

/// Whether the types `a` and `b` identify are the same type, when their
/// names say. A reference type is one type however it is spelled or named,
/// so two reference types are the same when what they refer to is; a
/// reference and a value never are. Any other type is itself only, compared
/// by id when both have a name: a type spelled out in place (an array) is a
/// type of its own at each declaration, so its name does not say, and the
/// answer is `None`.
fn same_named_type(types: &TypeEnvironment, a: TypeId, b: TypeId) -> Option<bool> {
    if a == b {
        return Some(true);
    }
    let (a_reference, b_reference) = (is_reference(types, a), is_reference(types, b));
    if a_reference != b_reference {
        return Some(false);
    }
    if a_reference {
        return same_named_type(types, types.referenced_type(a)?, types.referenced_type(b)?);
    }
    let named = |id| types.name_of(id).is_some();
    (named(a) && named(b)).then_some(false)
}

/// What a type is the type of: a variable, or an element of an array.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Variable,
    /// An element lies where the elements before it end, so it may not be
    /// viewed as a type of another size: an array as a shorter one, or a
    /// string as one of another length.
    Element,
}

/// Whether a variable of the type `variable` is held as one of the type
/// `viewed` is, so that an access through a reference to `viewed` reads the
/// value the variable holds and writes inside it:
///
/// - an elementary type, an enumeration and a subrange are held as another
///   type of the same [`Form`] is;
/// - an array is held as an array of no more elements whose elements are
///   held the same way, whatever its bounds are, since an index through the
///   reference is checked against the reference's bounds;
/// - a string is held as a string of the same encoding, of any length: a
///   store through the reference stops at the variable's own length;
/// - a structure is held as a structure of the same fields, a function
///   block as itself only, and a reference as a reference to a type of the
///   same representation.
fn held_alike(viewed: &SemanticType, variable: &SemanticType, place: Place) -> bool {
    match (viewed, variable) {
        (
            SemanticType::Array {
                element_type: viewed_element,
                dimensions: viewed_dimensions,
            },
            SemanticType::Array {
                element_type: variable_element,
                dimensions: variable_dimensions,
            },
        ) if place == Place::Variable => {
            let fits = match (
                element_count(viewed_dimensions),
                element_count(variable_dimensions),
            ) {
                (Some(viewed), Some(variable)) => viewed <= variable,
                _ => false,
            };
            fits && held_alike(viewed_element, variable_element, Place::Element)
        }
        (
            SemanticType::String {
                max_len: viewed_length,
                char_width: viewed_width,
            },
            SemanticType::String {
                max_len: variable_length,
                char_width: variable_width,
            },
        ) => {
            viewed_width == variable_width
                && (place == Place::Variable || viewed_length == variable_length)
        }
        _ => match (Form::of(viewed), Form::of(variable)) {
            (Some(viewed), Some(variable)) => viewed == variable,
            _ => viewed == variable,
        },
    }
}

/// How many elements an array of `dimensions` has, or `None` for an array
/// whose bounds are not known.
fn element_count(dimensions: &[ArrayDimension]) -> Option<i64> {
    if dimensions.is_empty() {
        return None;
    }
    Some(
        dimensions
            .iter()
            .map(|dimension| i64::from(dimension.upper) - i64::from(dimension.lower) + 1)
            .product(),
    )
}

/// How a slot holds a value of an elementary type, an enumeration or a
/// subrange.
///
/// A slot is 64 bits whatever the type. A value of 32 bits or fewer fills
/// the low 32 bits and is extended from them by their sign, and within those
/// 32 bits a value of 8 or 16 bits is extended by its own type's sign. So an
/// `INT` holding -1 and a `WORD` holding `16#FFFF` are held differently,
/// although both are 16 bits, and a `BOOL` is held as neither is: any value
/// but 0 and 1 is one it cannot have.
#[derive(PartialEq)]
enum Form {
    Bool,
    /// A value of `bits` bits. `signed` is whether a value narrower than 32
    /// bits is extended by its sign; wider values are all held one way.
    Bits {
        bits: u8,
        signed: bool,
    },
}

impl Form {
    /// The form of an elementary type that is not a string, of an
    /// enumeration, which is held as a `DINT` is, and of a subrange, which
    /// is held as its base type is; `None` for any other type.
    fn of(representation: &SemanticType) -> Option<Self> {
        let bits = |size: &ByteSized| match size {
            ByteSized::B8 => 8,
            ByteSized::B16 => 16,
            ByteSized::B32 => 32,
            ByteSized::B64 => 64,
        };
        match representation {
            SemanticType::Bool => Some(Form::Bool),
            SemanticType::Int { size } => Some(Form::Bits {
                bits: bits(size),
                signed: bits(size) < 32,
            }),
            SemanticType::UInt { size }
            | SemanticType::Bytes { size }
            | SemanticType::Real { size }
            | SemanticType::Time { size }
            | SemanticType::Date { size }
            | SemanticType::TimeOfDay { size }
            | SemanticType::DateAndTime { size } => Some(Form::Bits {
                bits: bits(size),
                signed: false,
            }),
            SemanticType::Enumeration { .. } => Some(Form::Bits {
                bits: 32,
                signed: false,
            }),
            SemanticType::Subrange { base_type, .. } => Form::of(base_type),
            SemanticType::String { .. }
            | SemanticType::Structure { .. }
            | SemanticType::Array { .. }
            | SemanticType::VariableLengthArray { .. }
            | SemanticType::Reference { .. }
            | SemanticType::FunctionBlock { .. }
            | SemanticType::Interface { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::type_attributes::TypeAttributes;
    use crate::type_environment::TypeEnvironmentBuilder;
    use ironplc_dsl::common::{MemberLayout, TypeName};

    fn elementary_types() -> TypeEnvironment {
        TypeEnvironmentBuilder::new()
            .with_elementary_types()
            .build()
            .unwrap()
    }

    #[test]
    fn binds_when_reference_has_no_target_id_then_judged_by_how_target_is_held() {
        let mut types = elementary_types();
        // A reference to an elementary type finds its target's id, so this
        // one refers to an array, which has none here.
        let array_of = |upper| {
            TypeAttributes::new(SemanticType::Array {
                element_type: Box::new(SemanticType::Bool),
                dimensions: vec![ArrayDimension { lower: 1, upper }],
            })
        };
        let to_four = types.insert_anonymous(TypeAttributes::new(SemanticType::Reference {
            target_type: Box::new(array_of(4).representation),
        }));
        let longer = types.insert_anonymous(array_of(8));
        let shorter = types.insert_anonymous(array_of(2));

        assert!(binds(&types, to_four, longer, false));
        assert!(!binds(&types, to_four, shorter, true));

        // An array whose bounds are not known has no room that is known.
        let unbounded = types.insert_anonymous(TypeAttributes::new(SemanticType::Array {
            element_type: Box::new(SemanticType::Bool),
            dimensions: vec![],
        }));
        assert!(!binds(&types, to_four, unbounded, true));
    }

    #[test]
    fn holds_when_reference_has_no_target_id_then_judged_by_how_target_is_held() {
        let mut types = elementary_types();
        // A reference to an elementary type finds its target's id, so these
        // refer to a structure, which has none here.
        let reference_to = |types: &mut TypeEnvironment, layout| {
            types.insert_anonymous(TypeAttributes::new(SemanticType::Reference {
                target_type: Box::new(SemanticType::Structure {
                    fields: vec![],
                    layout,
                }),
            }))
        };
        let to_struct = reference_to(&mut types, MemberLayout::Sequential);
        let to_same = reference_to(&mut types, MemberLayout::Sequential);
        let to_union = reference_to(&mut types, MemberLayout::Overlapping);

        assert!(holds(&types, to_struct, to_same, false));
        assert!(!holds(&types, to_struct, to_union, true));
    }

    #[test]
    fn binds_when_type_is_not_known_then_not_judged() {
        let mut types = elementary_types();
        let dword = types.id_of(&TypeName::from("DWORD")).unwrap();
        let to_dword = types.reference_to(dword).unwrap();
        let unknown = TypeId::from_raw(u32::MAX);

        assert!(binds(&types, unknown, dword, false));
        assert!(binds(&types, to_dword, unknown, false));
        assert!(holds(&types, unknown, unknown, false));
    }
}
