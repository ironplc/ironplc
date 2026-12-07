//! Semantic rule that an array initializer gives no more values than the
//! array has elements.
//!
//! An initializer lists element values in order, a repeated value (`3(0)`)
//! once for each repetition. Fewer values than elements is allowed: the rest
//! start at the element type's default. More has no element to go to.
//!
//! An array of arrays takes an array initializer for each of its elements,
//! `[[1, 2], [3, 4]]`, or its values flat, element by element of its
//! innermost arrays, `[1, 2, 3, 4]`. Array initializers are counted against
//! the elements of the array, and each is checked against the element type
//! in turn; flat values are counted against every element of every level.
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
    initializer_walk::{listing, run_initializer_rule, InitializerChecks, Listing},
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
            | ArrayInitialElementKind::Array(_)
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
    /// elements than they list values: than its own elements when they are
    /// array initializers, else than the elements of every level. Values
    /// of both forms have no count to compare; P4022 reports them.
    fn array(&mut self, array: TypeId, elements: &[ArrayInitialElementKind], span: SourceSpan) {
        let Some(declared) = self.types.get_by_id(array) else {
            return;
        };
        let representation = &declared.representation;
        let capacity = match listing(elements) {
            Listing::Innermost => element_count(representation),
            Listing::Elements => representation.array_total_elements().map(u128::from),
            Listing::Mixed => None,
        };
        let Some(capacity) = capacity else {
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

    rule_ok!(
        apply_when_array_of_arrays_lists_fitting_array_initializers_then_ok,
        "
TYPE
    ROW : ARRAY[0..2] OF INT;
    GRID : ARRAY[0..1] OF ROW;
END_TYPE
PROGRAM main
VAR
    a : ARRAY[0..1] OF ROW := [[10, 20, 30], [40, 50]];
    b : ARRAY[0..3] OF ROW := [2([1, 2, 3]), 2()];
    c : ARRAY[0..1] OF GRID := [[[1, 2, 3], [4]], [7, 8, 9, 10, 11, 12]];
END_VAR
END_PROGRAM"
    );

    rule_err!(
        apply_when_array_of_arrays_lists_more_array_initializers_than_elements_then_error,
        "
TYPE
    ROW : ARRAY[0..2] OF INT;
END_TYPE
PROGRAM main
VAR
    a : ARRAY[0..1] OF ROW := [[1], [2], [3]];
    b : ARRAY[0..1] OF ROW := [[1], 2()];
END_VAR
END_PROGRAM",
        [Problem::ArrayInitializerTooManyValues; 2]
    );

    // P4022 reports array initializers beside other values.
    rule_ok!(
        apply_when_array_initializers_beside_other_values_then_not_counted,
        "
TYPE
    ROW : ARRAY[0..2] OF INT;
END_TYPE
PROGRAM main
VAR
    a : ARRAY[0..1] OF ROW := [[1, 2, 3], 4, 5, 6];
    b : ARRAY[0..1] OF ROW := [1, 2, 3, 4, 5, [6]];
END_VAR
END_PROGRAM"
    );

    rule_err!(
        apply_when_array_initializer_element_has_more_values_than_element_then_error,
        "
TYPE
    ROW : ARRAY[0..2] OF INT;
    GRID : ARRAY[0..1] OF ROW;
END_TYPE
PROGRAM main
VAR
    a : ARRAY[0..2] OF ROW := [[1, 2, 3], 2([4, 5, 6, 7])];
    b : ARRAY[0..1] OF GRID := [[[1, 2, 3, 4]]];
END_VAR
END_PROGRAM",
        [Problem::ArrayInitializerTooManyValues; 2]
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
