//! Semantic rule that an array initializer gives no more values than the
//! array has elements.
//!
//! An initializer lists element values in order, a repeated value (`3(0)`)
//! once for each repetition. Fewer values than elements is allowed: the rest
//! start at the element type's default. More has no element to go to.
//!
//! An array of arrays takes its values flat, element by element of its
//! innermost arrays, so the values are counted against every element of
//! every level.
//!
//! The rule checks every place an array initializer can appear: a variable
//! declaration, the default of an array type or alias, the default of an
//! array field of a structure, and an array member of a structure or
//! function block instance initializer, including one that initializes an
//! element of an array of structures. [`crate::initializer_walk`] finds
//! them.
//!
//! See section 2.4.3.2.
//!
//! ## Passes
//!
//! ```ignore
//! PROGRAM main
//!    VAR
//!       a : ARRAY[1..3] OF DINT := [1, 2];
//!       b : ARRAY[1..4] OF DINT := [2(0), 1, 2];
//!    END_VAR
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//!    VAR
//!       a : ARRAY[1..3] OF DINT := [1, 2, 3, 4];
//!    END_VAR
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::*,
    core::SourceSpan,
    diagnostic::{Diagnostic, Label},
    type_id::TypeId,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

use crate::{
    initializer_walk::{run_initializer_rule, InitializerChecks},
    result::SemanticResult,
    semantic_context::SemanticContext,
    semantic_type::SemanticType,
    type_environment::TypeEnvironment,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_initializer_rule(
        context.types(),
        RuleArrayInitializerLength {
            types: context.types(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleArrayInitializerLength<'a> {
    types: &'a TypeEnvironment,
    diagnostics: Vec<Diagnostic>,
}

/// The number of values `elements` list, each repetition counted.
fn value_count(elements: &[ArrayInitialElementKind]) -> u128 {
    elements.iter().fold(0u128, |count, element| {
        count.saturating_add(match element {
            ArrayInitialElementKind::Constant(_)
            | ArrayInitialElementKind::EnumValue(_)
            | ArrayInitialElementKind::Structure(_)
            | ArrayInitialElementKind::Expression(_) => 1,
            ArrayInitialElementKind::Repeated(repeated) => {
                let each = match repeated.init.as_ref() {
                    Some(inner) => value_count(std::slice::from_ref(inner)),
                    None => 1,
                };
                repeated.size.value.saturating_mul(each)
            }
        })
    })
}

/// The number of values an array of `representation` takes: its elements,
/// and for an array of arrays the elements of every level. `None` when the
/// type is not an array or its size is not known.
fn element_count(representation: &SemanticType) -> Option<u128> {
    let SemanticType::Array { element_type, .. } = representation else {
        return None;
    };
    let count = u128::from(representation.array_total_elements()?);
    match element_type.as_ref() {
        inner @ SemanticType::Array { .. } => count.checked_mul(element_count(inner)?),
        _ => Some(count),
    }
}

impl InitializerChecks for RuleArrayInitializerLength<'_> {
    /// Reports `elements` when an array of the type `array` has fewer
    /// elements than they list values.
    fn array(&mut self, array: TypeId, elements: &[ArrayInitialElementKind], span: SourceSpan) {
        let Some(capacity) = self
            .types
            .get_by_id(array)
            .and_then(|declared| element_count(&declared.representation))
        else {
            return;
        };
        let given = value_count(elements);
        if given > capacity {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::ArrayInitializerTooManyValues,
                    Label::span(span, "Array initializer"),
                )
                .with_context("elements", &capacity.to_string())
                .with_context("values", &given.to_string()),
            );
        }
    }

    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    rule_ok!(
        apply_when_fewer_values_than_elements_then_ok,
        "
PROGRAM main
VAR
    a : ARRAY[1..3] OF DINT := [1, 2];
    b : ARRAY[1..4] OF DINT := [2(0), 1, 2];
    c : ARRAY[1..2, 1..2] OF DINT := [1, 2, 3, 4];
END_VAR
END_PROGRAM"
    );

    rule_err!(
        apply_when_variable_initializer_has_more_values_than_elements_then_error,
        "
PROGRAM main
VAR
    a : ARRAY[1..3] OF DINT := [1, 2, 3, 4];
END_VAR
END_PROGRAM",
        [Problem::ArrayInitializerTooManyValues]
    );

    rule_err!(
        apply_when_repetition_exceeds_elements_then_error,
        "
PROGRAM main
VAR
    a : ARRAY[1..3] OF DINT := [1, 3(0)];
END_VAR
END_PROGRAM",
        [Problem::ArrayInitializerTooManyValues]
    );

    rule_err!(
        apply_when_array_type_default_has_too_many_values_then_error,
        "
TYPE
    ARR : ARRAY[1..2] OF INT := [1, 2, 3];
END_TYPE",
        [Problem::ArrayInitializerTooManyValues]
    );

    rule_err!(
        apply_when_structure_field_default_has_too_many_values_then_error,
        "
TYPE
    S : STRUCT arr : ARRAY[1..2] OF INT := [1, 2, 3]; END_STRUCT;
END_TYPE",
        [Problem::ArrayInitializerTooManyValues]
    );

    rule_err!(
        apply_when_structure_initializer_member_has_too_many_values_then_error,
        "
TYPE
    S : STRUCT arr : ARRAY[1..2] OF INT; END_STRUCT;
END_TYPE
PROGRAM main
VAR
    s : S := (arr := [1, 2, 3]);
END_VAR
END_PROGRAM",
        [Problem::ArrayInitializerTooManyValues]
    );

    rule_err!(
        apply_when_array_of_structures_has_more_structures_than_elements_then_error,
        "
TYPE
    S : STRUCT a : INT; END_STRUCT;
END_TYPE
PROGRAM main
VAR
    x : ARRAY[1..2] OF S := [(a := 1), 2((a := 2))];
END_VAR
END_PROGRAM",
        [Problem::ArrayInitializerTooManyValues]
    );

    rule_ok!(
        apply_when_array_of_structures_element_array_field_fits_then_ok,
        "
TYPE
    S : STRUCT arr : ARRAY[1..2] OF INT; END_STRUCT;
END_TYPE
PROGRAM main
VAR
    x : ARRAY[1..2] OF S := [(arr := [1, 2]), 1((arr := [3]))];
END_VAR
END_PROGRAM"
    );

    rule_err!(
        apply_when_array_of_structures_element_array_field_has_too_many_values_then_error,
        "
TYPE
    S : STRUCT arr : ARRAY[1..2] OF INT; END_STRUCT;
    ROW : ARRAY[1..2] OF S;
END_TYPE
PROGRAM main
VAR
    x : ARRAY[1..2] OF ROW := [(arr := [1, 2]), 2((arr := [1, 2, 3]))];
END_VAR
END_PROGRAM",
        [Problem::ArrayInitializerTooManyValues]
    );

    rule_err!(
        apply_when_array_type_default_element_array_field_has_too_many_values_then_error,
        "
TYPE
    S : STRUCT arr : ARRAY[1..2] OF INT; END_STRUCT;
    A : ARRAY[1..2] OF S := [(arr := [1, 2, 3])];
END_TYPE",
        [Problem::ArrayInitializerTooManyValues]
    );

    rule_err_at!(
        apply_when_too_many_values_then_labels_variable,
        "
PROGRAM main
VAR
    limits : ARRAY[1..1] OF DINT := [10, 20];
END_VAR
END_PROGRAM",
        Problem::ArrayInitializerTooManyValues,
        "limits"
    );
}
