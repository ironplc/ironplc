//! What the type of a variable passed for a `VAR_IN_OUT` must be.
//!
//! A `VAR_IN_OUT` refers to the caller's variable: the callee reads and
//! writes the caller's storage as a variable of the parameter's type. So the
//! question is not whether a value converts, which
//! [`value_type`](crate::value_type) answers, but whether that storage *is*
//! one of the parameter's type (`specs/design/var-in-out-parameters.md`,
//! "Semantics"). A 20 character string written through a `STRING[20]`
//! parameter that refers to a `STRING[4]` overwrites whatever is stored
//! after it.
//!
//! Two types may differ, and only where the callee still stays within the
//! caller's storage:
//!
//! - a string may hold more characters than the parameter does, as TwinCAT
//!   accepts: the callee reads and writes the first ones;
//! - an instance of a function block may be of a block derived from the
//!   parameter's, as TwinCAT and CODESYS accept: it has every variable the
//!   parameter's block has.

use ironplc_dsl::textual::{Expr, ExprType};
use ironplc_dsl::type_id::TypeId;
use ironplc_parser::options::CompilerOptions;

use crate::semantic_type::SemanticType;
use crate::type_compat::is_checkable_type;
use crate::type_environment::TypeEnvironment;
use crate::value_type::{describe, operand_name_of, StoredMismatch};

/// The type of a `VAR_IN_OUT`, and whether it is a `VAR_IN_OUT CONSTANT`.
#[derive(Clone, Copy)]
pub(crate) struct InOutType {
    pub(crate) type_id: TypeId,
    /// Whether the callee only reads the variable. A string it only reads
    /// may be of any length, as TwinCAT and CODESYS accept.
    pub(crate) is_read_only: bool,
}

/// Checks that the variable `argument` may be passed for a `VAR_IN_OUT` of
/// the type `parameter`. No option changes the answer, except the length of
/// a string declared without one.
///
/// `Ok` where there is nothing to compare, or another check answers:
///
/// - `argument` has no type of its own: an untyped literal, `NULL`, or an
///   expression whose type did not resolve;
/// - the parameter is a variable-length array
///   (`rule_variable_length_array_argument`) or an interface
///   (`rule_interface_conversion`);
/// - the parameter is a reference and `argument` is not. A TwinCAT
///   `REFERENCE TO` variable reads as the variable it refers to, and the
///   parameter's type does not say whether it was declared `REFERENCE TO` or
///   `REF_TO`, so such an argument cannot be told from a mistake here.
pub(crate) fn check(
    types: &TypeEnvironment,
    parameter: InOutType,
    argument: &Expr,
    options: &CompilerOptions,
) -> Result<(), StoredMismatch> {
    let Some(actual) = argument.expr_type.as_ref().and_then(ExprType::type_id) else {
        return Ok(());
    };
    let storage = Storage {
        types,
        default_string_length: options.policy_default_string_length,
    };
    if storage.accepts(parameter, actual) {
        return Ok(());
    }
    Err(StoredMismatch {
        expected: storage.describe(parameter.type_id),
        actual: storage.describe(actual),
    })
}

/// How types are stored: what the environment records, and the length of a
/// string declared without one.
struct Storage<'a> {
    types: &'a TypeEnvironment,
    default_string_length: u16,
}

impl Storage<'_> {
    /// Whether a variable of type `actual` may be passed for `parameter`, or
    /// the pair is not judged here (see [`check`]).
    fn accepts(&self, parameter: InOutType, actual: TypeId) -> bool {
        let expected = parameter.type_id;
        let (Some(expected_type), Some(actual_type)) =
            (self.types.get_by_id(expected), self.types.get_by_id(actual))
        else {
            return true;
        };
        match (&expected_type.representation, &actual_type.representation) {
            (SemanticType::VariableLengthArray { .. } | SemanticType::Interface { .. }, _) => true,
            (SemanticType::Reference { .. }, actual) if !actual.is_reference() => true,
            (
                SemanticType::String {
                    max_len: expected_len,
                    char_width: expected_width,
                },
                SemanticType::String {
                    max_len: actual_len,
                    char_width: actual_width,
                },
            ) => {
                expected_width == actual_width
                    && (parameter.is_read_only
                        || self.capacity(*actual_len) >= self.capacity(*expected_len))
            }
            (SemanticType::FunctionBlock { .. }, SemanticType::FunctionBlock { .. }) => {
                self.is_block_or_derived(expected, actual)
            }
            _ => self.same(expected, actual),
        }
    }

    /// Whether the function block type `actual` is `expected`, or is derived
    /// from it.
    fn is_block_or_derived(&self, expected: TypeId, actual: TypeId) -> bool {
        let name = |id| self.types.name_of(self.types.alias_root(id));
        match (name(expected), name(actual)) {
            (Some(expected), Some(actual)) => {
                self.types.supertypes().is_subtype_of(actual, expected)
            }
            _ => self.same(expected, actual),
        }
    }

    /// Whether the types `a` and `b` store the same values in the same way.
    ///
    /// An alias is the type it names, and a subrange its base type. Arrays
    /// are the same when their bounds and their element types are, whether
    /// or not they are named, and strings when they hold as many characters:
    /// the elements of an array of another string are elsewhere, so a longer
    /// string is not accepted there. Any other type is the same as itself
    /// alone: two structures that list the same fields are two types.
    fn same(&self, a: TypeId, b: TypeId) -> bool {
        let (a, b) = (self.types.alias_root(a), self.types.alias_root(b));
        if a == b {
            return true;
        }
        let (Some(a_type), Some(b_type)) = (self.types.get_by_id(a), self.types.get_by_id(b))
        else {
            return false;
        };
        match (&a_type.representation, &b_type.representation) {
            (
                SemanticType::String {
                    max_len: a_len,
                    char_width: a_width,
                },
                SemanticType::String {
                    max_len: b_len,
                    char_width: b_width,
                },
            ) => a_width == b_width && self.capacity(*a_len) == self.capacity(*b_len),
            (
                SemanticType::Array {
                    dimensions: a_dimensions,
                    element_type: a_element,
                },
                SemanticType::Array {
                    dimensions: b_dimensions,
                    element_type: b_element,
                },
            ) => {
                a_dimensions == b_dimensions
                    && self
                        .same_if_known(self.types.element_type(a), self.types.element_type(b))
                        .unwrap_or(a_element == b_element)
            }
            (
                SemanticType::Reference { target_type: a_of },
                SemanticType::Reference { target_type: b_of },
            ) => self
                .same_if_known(self.types.referenced_type(a), self.types.referenced_type(b))
                .unwrap_or(a_of == b_of),
            // `same_type` does not compare the members of two enumerations
            // spelled in place.
            (
                SemanticType::Enumeration {
                    members: a_members, ..
                },
                SemanticType::Enumeration {
                    members: b_members, ..
                },
            ) => self.types.same_type(a, b) && a_members.same_members(b_members),
            _ => self.same_elementary(a, b) || self.types.same_type(a, b),
        }
    }

    /// Whether `a` and `b` are the same, or `None` when either is not known.
    fn same_if_known(&self, a: Option<TypeId>, b: Option<TypeId>) -> Option<bool> {
        Some(self.same(a?, b?))
    }

    /// Whether `a` and `b` are operated as the same elementary type.
    fn same_elementary(&self, a: TypeId, b: TypeId) -> bool {
        let name = operand_name_of(self.types, a);
        name.as_ref().is_some_and(is_checkable_type) && name == operand_name_of(self.types, b)
    }

    /// The number of characters a string declared with the length `declared`
    /// holds.
    fn capacity(&self, declared: Option<u128>) -> u128 {
        declared.unwrap_or(u128::from(self.default_string_length))
    }

    /// The type `id` as a diagnostic shows it: a string with the number of
    /// characters it holds, which may be all that two of them differ in, and
    /// any other type by the name it is operated as, or its shape when it
    /// has none.
    fn describe(&self, id: TypeId) -> String {
        if let Some(SemanticType::String {
            max_len,
            char_width,
        }) = self.types.get_by_id(id).map(|ty| &ty.representation)
        {
            let keyword = if char_width.is_wide() {
                "WSTRING"
            } else {
                "STRING"
            };
            return format!("{keyword}[{}]", self.capacity(*max_len));
        }
        operand_name_of(self.types, id)
            .map_or_else(|| describe(self.types, id), |name| name.to_string())
    }
}
