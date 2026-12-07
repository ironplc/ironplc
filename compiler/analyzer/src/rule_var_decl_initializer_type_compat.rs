//! Semantic rule that variable initializers must be type-compatible
//! with the declared variable type.
//!
//! A variable's constant initial value is checked against the variable's
//! type. The elements of every array initializer are checked against the
//! array's element type: a structure or function block instance element
//! takes a structure initializer, `(a := 1)`, and no other element does.
//! [`crate::initializer_walk`] finds each array initializer: of a variable,
//! of an array or alias `TYPE`, of a structure field's default, and an array
//! member of a structure or function block instance initializer.
//!
//! See section 2.4.3.
//!
//! ## Passes
//!
//! ```ignore
//! PROGRAM main
//!    VAR
//!       counter : INT := 10;
//!    END_VAR
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//!    VAR
//!       counter : INT := 10.0;
//!    END_VAR
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::*,
    core::{Located, SourceSpan},
    diagnostic::{Diagnostic, Label},
    time::TemporalWidth,
    type_id::TypeId,
    visitor::Visitor,
};
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    initializer_walk::{run_initializer_rule, InitializerChecks},
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    semantic_type::{ByteSized, SemanticType},
    type_environment::TypeEnvironment,
};
use ironplc_parser::options::CompilerOptions;

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    let mut diagnostics = run_rule(
        RuleInitializerTypeCompat {
            type_environment: context.types(),
            diagnostics: Vec::new(),
        },
        lib,
    )
    .err()
    .unwrap_or_default();
    diagnostics.extend(
        run_initializer_rule(
            context.types(),
            RuleArrayElementForm {
                types: context.types(),
                diagnostics: Vec::new(),
            },
            lib,
        )
        .err()
        .unwrap_or_default(),
    );
    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(diagnostics)
    }
}

struct RuleInitializerTypeCompat<'a> {
    type_environment: &'a TypeEnvironment,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleInitializerTypeCompat<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

/// Checks whether a constant literal is type-compatible with the target type.
/// Whether a temporal literal of `width` can initialize storage of `size`.
///
/// The 32-bit member widens into the 64-bit one, holding the same unit in more
/// bits, so it fits either. The 64-bit member fits only 64-bit storage.
fn fits_width(width: TemporalWidth, size: &ByteSized) -> bool {
    match width {
        TemporalWidth::Short => true,
        TemporalWidth::Long => matches!(size, ByteSized::B64),
    }
}

fn is_compatible(constant: &ConstantKind, target: &SemanticType) -> bool {
    match target {
        SemanticType::Bool => matches!(constant, ConstantKind::Boolean(_)),
        SemanticType::Int { .. } | SemanticType::UInt { .. } => {
            matches!(
                constant,
                ConstantKind::IntegerLiteral(_) | ConstantKind::BitStringLiteral(_)
            )
        }
        SemanticType::Real { .. } => {
            matches!(
                constant,
                ConstantKind::RealLiteral(_) | ConstantKind::IntegerLiteral(_)
            )
        }
        SemanticType::Bytes { .. } => {
            matches!(
                constant,
                ConstantKind::IntegerLiteral(_) | ConstantKind::BitStringLiteral(_)
            )
        }
        SemanticType::String { .. } => matches!(constant, ConstantKind::CharacterString(_)),
        // A temporal literal names its own member of the family, so the size
        // is compared as well as the kind: `TIME#` initializes an `LTIME`
        // because the short member widens, while `LTIME#` does not initialize
        // a `TIME` -- the long member exists to hold what the short one
        // cannot.
        SemanticType::Time { size } => {
            matches!(constant, ConstantKind::Duration(lit) if fits_width(lit.width, size))
        }
        SemanticType::Date { size } => {
            matches!(constant, ConstantKind::Date(lit) if fits_width(lit.width, size))
        }
        SemanticType::TimeOfDay { size } => {
            matches!(constant, ConstantKind::TimeOfDay(lit) if fits_width(lit.width, size))
        }
        SemanticType::DateAndTime { size } => {
            matches!(constant, ConstantKind::DateAndTime(lit) if fits_width(lit.width, size))
        }
        SemanticType::Subrange { base_type, .. } => is_compatible(constant, base_type),
        // Complex types (Enumeration, Structure, Array, FunctionBlock, Function)
        // use different InitialValueAssignmentKind variants, not Simple.
        _ => true,
    }
}

/// Whether the innermost elements of the array `representation` are
/// structures or function block instances. `None` for anything but an
/// array.
fn has_aggregate_elements(representation: &SemanticType) -> Option<bool> {
    match representation {
        SemanticType::Array { element_type, .. } => match element_type.as_ref() {
            inner @ SemanticType::Array { .. } => has_aggregate_elements(inner),
            element => Some(element.has_members()),
        },
        _ => None,
    }
}

/// Whether `element`, an element of an array initializer, has the form an
/// element of the array takes: the fields of a structure or function block
/// instance when the elements are `aggregate`, a constant or an enumerated
/// value when they are not.
fn element_has_form(element: &ArrayInitialElementKind, aggregate: bool) -> bool {
    match element {
        ArrayInitialElementKind::Structure(_) => aggregate,
        ArrayInitialElementKind::Constant(_) | ArrayInitialElementKind::EnumValue(_) => !aggregate,
        ArrayInitialElementKind::Repeated(repeated) => repeated
            .init
            .as_ref()
            .as_ref()
            .is_none_or(|inner| element_has_form(inner, aggregate)),
        // Only the analyzer makes one, after this rule runs.
        ArrayInitialElementKind::Expression(_) => true,
    }
}

impl Visitor<Infallible> for RuleInitializerTypeCompat<'_> {
    type Value = ();

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
        // TODO: extend type compatibility checking to other InitialValueAssignmentKind
        // variants. Currently only Simple (literal constant) initializers are validated.
        // Other variants that could benefit from checking:
        // - String: validate string initializer against declared type
        // - EnumeratedValues: validate inline enumeration initializer
        // - EnumeratedType: validate named enumeration initializer
        // - Subrange: validate subrange initializer value is within bounds
        // - Structure: validate structure field initializer types
        // - Array: validate the constants of array elements against the
        //   element type (the form of each element is checked by
        //   `RuleArrayElementForm`)
        if let InitialValueAssignmentKind::Simple(si) = &node.initializer {
            if let Some(constant) = &si.initial_value {
                if let Some(type_attrs) = self.type_environment.get(&si.type_name) {
                    if !is_compatible(constant, &type_attrs.representation) {
                        self.diagnostics.push(
                            Diagnostic::problem(
                                Problem::InitializerTypeMismatch,
                                Label::span(node.span(), "Variable declaration"),
                            )
                            .with_context("variable", &node.identifier.to_string()),
                        );
                    }
                }
            }
        }

        node.recurse_visit(self)
    }
}

/// Checks the form of the elements of every array initializer against the
/// array's element type.
struct RuleArrayElementForm<'a> {
    types: &'a TypeEnvironment,
    diagnostics: Vec<Diagnostic>,
}

impl InitializerChecks for RuleArrayElementForm<'_> {
    /// Reports `elements` when one of them does not have the form an
    /// element of the array type `array` takes.
    fn array(&mut self, array: TypeId, elements: &[ArrayInitialElementKind], span: SourceSpan) {
        let Some(aggregate) = self
            .types
            .get_by_id(array)
            .and_then(|attributes| has_aggregate_elements(&attributes.representation))
        else {
            return;
        };
        if elements
            .iter()
            .all(|element| element_has_form(element, aggregate))
        {
            return;
        }
        let mut diagnostic = Diagnostic::problem(
            Problem::InitializerTypeMismatch,
            Label::span(span, "Array initializer"),
        );
        if let Some(element) = self
            .types
            .innermost_element_type(array)
            .and_then(|element| self.types.name_of(element))
        {
            diagnostic = diagnostic.with_context("element type", &element.to_string());
        }
        self.diagnostics.push(diagnostic);
    }

    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

#[cfg(test)]
mod test {
    use crate::test_helpers::{diagnostic_codes, rule_diagnostics};

    use super::*;
    use ironplc_parser::options::{CompilerOptions, Dialect};
    use ironplc_problems::Problem;

    rule_ok!(
        apply_when_int_var_with_integer_literal_then_ok,
        "
PROGRAM main
VAR
    x : INT := 10;
END_VAR
END_PROGRAM"
    );

    rule_ok!(
        apply_when_real_var_with_real_literal_then_ok,
        "
PROGRAM main
VAR
    x : REAL := 10.0;
END_VAR
END_PROGRAM"
    );

    rule_ok!(
        apply_when_real_var_with_integer_literal_then_ok,
        "
PROGRAM main
VAR
    x : REAL := 10;
END_VAR
END_PROGRAM"
    );

    rule_ok!(
        apply_when_bool_var_with_boolean_literal_then_ok,
        "
PROGRAM main
VAR
    x : BOOL := TRUE;
END_VAR
END_PROGRAM"
    );

    rule_err!(
        apply_when_array_of_structures_initialized_with_constants_then_error,
        "
TYPE Item : STRUCT a : DINT; END_STRUCT; END_TYPE
PROGRAM main
VAR
    arr : ARRAY[1..2] OF Item := [1, 2];
END_VAR
END_PROGRAM",
        [Problem::InitializerTypeMismatch]
    );

    rule_ok!(
        apply_when_array_of_structures_initialized_with_structures_then_ok,
        "
TYPE Item : STRUCT a : DINT; END_STRUCT; Row : ARRAY[1..2] OF Item; END_TYPE
PROGRAM main
VAR
    arr : ARRAY[1..3] OF Item := [(a := 1), 2((a := 2))];
    rows : ARRAY[1..2] OF Row := [(a := 1), 3()];
END_VAR
END_PROGRAM"
    );

    rule_err!(
        apply_when_array_of_structures_mixes_structure_and_constant_then_error,
        "
TYPE Item : STRUCT a : DINT; END_STRUCT; END_TYPE
PROGRAM main
VAR
    arr : ARRAY[1..2] OF Item := [(a := 1), 2(5)];
END_VAR
END_PROGRAM",
        [Problem::InitializerTypeMismatch]
    );

    rule_err!(
        apply_when_array_of_integers_initialized_with_structure_then_error,
        "
PROGRAM main
VAR
    arr : ARRAY[1..2] OF DINT := [1, (a := 2)];
END_VAR
END_PROGRAM",
        [Problem::InitializerTypeMismatch]
    );

    rule_err_at!(
        apply_when_array_type_of_structures_given_constants_then_error,
        "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    A : ARRAY[1..2] OF S := [1, 2];
END_TYPE",
        Problem::InitializerTypeMismatch,
        "A"
    );

    rule_err_at!(
        apply_when_array_type_of_integers_given_structure_then_error,
        "
TYPE
    B : ARRAY[1..2] OF DINT := [(a := 1)];
END_TYPE",
        Problem::InitializerTypeMismatch,
        "B"
    );

    rule_err_at!(
        apply_when_structure_field_default_array_of_structures_given_constants_then_error,
        "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    H : STRUCT items : ARRAY[1..2] OF S := [1, 2]; END_STRUCT;
END_TYPE",
        Problem::InitializerTypeMismatch,
        "items"
    );

    rule_err!(
        apply_when_alias_of_array_of_structures_given_constants_then_error,
        "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    A : ARRAY[1..2] OF S;
    B : A := [1, 2];
END_TYPE",
        [Problem::InitializerTypeMismatch]
    );

    rule_err_at!(
        apply_when_structure_initializer_array_member_given_constants_then_error,
        "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    H : STRUCT items : ARRAY[1..2] OF S; END_STRUCT;
END_TYPE
PROGRAM main
VAR
    h : H := (ITEMS := [1, 2]);
END_VAR
END_PROGRAM",
        Problem::InitializerTypeMismatch,
        "ITEMS"
    );

    rule_err!(
        apply_when_type_declared_from_structure_array_member_given_constants_then_error,
        "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    H : STRUCT items : ARRAY[1..2] OF S; END_STRUCT;
    H2 : H := (items := [1, 2]);
END_TYPE",
        [Problem::InitializerTypeMismatch]
    );

    rule_err!(
        apply_when_function_block_initializer_array_member_given_structure_then_error,
        "
FUNCTION_BLOCK Block
VAR_INPUT items : ARRAY[1..2] OF DINT; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR
    b : Block := (items := [(a := 1)]);
END_VAR
END_PROGRAM",
        [Problem::InitializerTypeMismatch]
    );

    rule_err!(
        apply_when_array_element_array_member_given_constants_then_error,
        "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    H : STRUCT items : ARRAY[1..2] OF S; END_STRUCT;
END_TYPE
PROGRAM main
VAR
    list : ARRAY[1..2] OF H := [(items := [1, 2])];
END_VAR
END_PROGRAM",
        [Problem::InitializerTypeMismatch]
    );

    /// The field default example of
    /// `docs/reference/compiler/problems/P4022.rst`.
    const DOCUMENTED_FIELD_DEFAULT: &str = "
TYPE
    Point : STRUCT
        x : DINT;
        y : DINT;
    END_STRUCT;
    Route : STRUCT
        stops : ARRAY [1..2] OF Point := [0, 0];
    END_STRUCT;
END_TYPE

PROGRAM main
VAR
    commute : Route;
END_VAR
END_PROGRAM";

    rule_err_at!(
        apply_when_documented_field_default_example_then_error,
        DOCUMENTED_FIELD_DEFAULT,
        Problem::InitializerTypeMismatch,
        "stops"
    );

    rule_ok!(
        apply_when_documented_fixed_field_default_example_then_ok,
        &DOCUMENTED_FIELD_DEFAULT.replace("[0, 0]", "[(x := 0, y := 0), (x := 1, y := 1)]")
    );

    rule_ok!(
        apply_when_type_declarations_give_elements_their_form_then_ok,
        "
TYPE
    S : STRUCT a : DINT; END_STRUCT;
    A : ARRAY[1..2] OF S := [(a := 1), (a := 2)];
    B : ARRAY[1..2] OF DINT := [1, 2];
    H : STRUCT items : ARRAY[1..2] OF S := [(a := 1)]; END_STRUCT;
    H2 : H := (items := [1((a := 2))]);
END_TYPE
PROGRAM main
VAR
    h : H := (items := [(a := 3)]);
END_VAR
END_PROGRAM"
    );

    rule_ok!(
        apply_when_array_of_integers_initialized_with_constants_then_ok,
        "
PROGRAM main
VAR
    arr : ARRAY[1..2] OF DINT := [1, 2];
END_VAR
END_PROGRAM"
    );

    rule_ok!(
        apply_when_no_initializer_then_ok,
        "
PROGRAM main
VAR
    x : INT;
END_VAR
END_PROGRAM"
    );

    rule_ok!(
        apply_when_uint_var_with_integer_literal_then_ok,
        "
PROGRAM main
VAR
    x : UINT := 5;
END_VAR
END_PROGRAM"
    );

    rule_ok!(
        apply_when_int_var_with_negative_integer_literal_then_ok,
        "
PROGRAM main
VAR
    x : INT := -10;
END_VAR
END_PROGRAM"
    );

    rule_ok!(
        apply_when_real_var_with_negative_real_literal_then_ok,
        "
PROGRAM main
VAR
    x : REAL := -10.0;
END_VAR
END_PROGRAM"
    );

    rule_err!(
        apply_when_int_var_with_real_literal_then_error,
        "
PROGRAM main
VAR
    dummy : INT := 10.0;
END_VAR
END_PROGRAM",
        [Problem::InitializerTypeMismatch]
    );

    rule_err_at!(
        apply_when_bool_var_with_integer_literal_then_error,
        "
PROGRAM main
VAR
    x : BOOL := 1;
END_VAR
END_PROGRAM",
        Problem::InitializerTypeMismatch,
        "x"
    );

    rule_err!(
        apply_when_real_var_with_boolean_literal_then_error,
        "
PROGRAM main
VAR
    x : REAL := TRUE;
END_VAR
END_PROGRAM",
        [Problem::InitializerTypeMismatch]
    );

    rule_err!(
        apply_when_int_var_with_string_literal_then_error,
        "
PROGRAM main
VAR
    x : INT := 'hello';
END_VAR
END_PROGRAM",
        [Problem::InitializerTypeMismatch]
    );

    #[test]
    fn apply_when_bool_var_with_integer_one_and_rusty_dialect_then_ok() {
        let program = "
PROGRAM main
VAR
    x : BOOL := 1;
END_VAR
END_PROGRAM";

        let options = CompilerOptions::from_dialect(Dialect::Rusty);
        let diagnostics = rule_diagnostics(apply, program, &options);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn apply_when_bool_var_with_integer_zero_and_rusty_dialect_then_ok() {
        let program = "
PROGRAM main
VAR
    x : BOOL := 0;
END_VAR
END_PROGRAM";

        let options = CompilerOptions::from_dialect(Dialect::Rusty);
        let diagnostics = rule_diagnostics(apply, program, &options);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn apply_when_bool_var_with_integer_two_and_rusty_dialect_then_error() {
        let program = "
PROGRAM main
VAR
    x : BOOL := 2;
END_VAR
END_PROGRAM";

        let options = CompilerOptions::from_dialect(Dialect::Rusty);
        let diagnostics = rule_diagnostics(apply, program, &options);
        assert_eq!(
            diagnostic_codes(&diagnostics),
            [Problem::InitializerTypeMismatch.code()]
        );
    }
}
