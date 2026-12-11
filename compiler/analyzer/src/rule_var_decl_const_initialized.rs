//! Semantic rule that variables declared with the `CONSTANT`
//! qualifier class must have initial values.
//!
//! See section 2.4.3.
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION_BLOCK LOGGER
//!    VAR CONSTANT
//!       ResetCounterValue : INT := 1;
//!    END_VAR
//! END_FUNCTION_BLOCK
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! FUNCTION_BLOCK LOGGER
//!    VAR CONSTANT
//!       ResetCounterValue : INT;
//!    END_VAR
//! END_FUNCTION_BLOCK
//! ```
//!
//! ## Todo
//!
//! I don't know if it is possible to have an external
//! reference where one part declares the value and another
//! references the value (and still be constant).
use ironplc_dsl::{
    common::*,
    core::Located,
    diagnostic::{Diagnostic, Label},
    visitor::Visitor,
};
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    semantic_type::SemanticType,
    type_environment::TypeEnvironment,
};
use ironplc_parser::options::CompilerOptions;

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleConstantVarsInitialized {
            type_environment: context.types(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleConstantVarsInitialized<'a> {
    type_environment: &'a TypeEnvironment,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleConstantVarsInitialized<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl<'a> Visitor<Infallible> for RuleConstantVarsInitialized<'a> {
    type Value = ();

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
        if node.var_type == VariableType::External {
            // If the variable type is external, than it must be initialized
            // somewhere else and therefore we do not need to check here.
            return node.recurse_visit(self);
        }

        match node.qualifier {
            DeclarationQualifier::Constant => match &node.initializer {
                // A CONSTANT declaration with no initializer at all is not
                // handled yet. Record that and move on to the next
                // declaration, so the rest of the library is still checked.
                InitialValueAssignmentKind::None(sp) => {
                    self.diagnostics
                        .push(Diagnostic::todo_with_span(sp.clone()));
                }
                InitialValueAssignmentKind::Simple(si) => match si.initial_value {
                    Some(_) => {}
                    None => {
                        self.diagnostics.push(
                            Diagnostic::problem(
                                Problem::ConstantMustHaveInitializer,
                                Label::span(node.span(), "Variable"),
                            )
                            .with_context("variable", &node.identifier.to_string()),
                        );
                    }
                },
                InitialValueAssignmentKind::String(str) => match str.initial_value {
                    Some(_) => {}
                    None => {
                        self.diagnostics.push(
                            Diagnostic::problem(
                                Problem::ConstantMustHaveInitializer,
                                Label::span(node.span(), "Variable declaration"),
                            )
                            .with_context("variable", &node.identifier.to_string()),
                        );
                    }
                },
                InitialValueAssignmentKind::EnumeratedValues(spec) => match spec.initial_value {
                    Some(_) => {}
                    None => {
                        self.diagnostics.push(
                            Diagnostic::problem(
                                Problem::ConstantMustHaveInitializer,
                                Label::span(node.span(), "Variable declaration"),
                            )
                            .with_context("variable", &node.identifier.to_string()),
                        );
                    }
                },
                InitialValueAssignmentKind::EnumeratedType(type_init) => {
                    match type_init.initial_value {
                        Some(_) => {}
                        None => self.diagnostics.push(
                            Diagnostic::problem(
                                Problem::ConstantMustHaveInitializer,
                                Label::span(node.span(), "Variable declaration"),
                            )
                            .with_context("variable", &node.identifier.to_string()),
                        ),
                    }
                }
                InitialValueAssignmentKind::FunctionBlock(_)
                | InitialValueAssignmentKind::FunctionBlockCall(_) => {
                    // Function blocks cannot be CONSTANT - this is handled by
                    // rule_var_decl_const_not_fb, so skip initialization checking here.
                }
                // An interface variable cannot be initialized, so a CONSTANT
                // one would always refer to nothing.
                InitialValueAssignmentKind::Interface(_) => self.diagnostics.push(
                    Diagnostic::problem(
                        Problem::ConstantMustHaveInitializer,
                        Label::span(node.span(), "Variable declaration"),
                    )
                    .with_context("variable", &node.identifier.to_string()),
                ),
                // A named subrange is resolved to a concrete kind before semantic
                // rules run; what remains here is an inline subrange.
                InitialValueAssignmentKind::Subrange(subrange) => {
                    if subrange.initial_value.is_none() {
                        self.diagnostics.push(
                            Diagnostic::problem(
                                Problem::ConstantMustHaveInitializer,
                                Label::span(node.span(), "Variable declaration"),
                            )
                            .with_context("variable", &node.identifier.to_string()),
                        );
                    }
                }
                InitialValueAssignmentKind::Structure(struct_init) => {
                    // For const structures, verify that all fields without defaults
                    // are explicitly initialized in the variable declaration.
                    self.validate_const_structure_init(node, struct_init);
                }
                InitialValueAssignmentKind::Array(array_init) => {
                    if array_init.initial_values.is_empty() {
                        self.diagnostics.push(
                            Diagnostic::problem(
                                Problem::ConstantMustHaveInitializer,
                                Label::span(node.span(), "Variable declaration"),
                            )
                            .with_context("variable", &node.identifier.to_string()),
                        );
                    }
                }
                InitialValueAssignmentKind::Reference(ref_init) => {
                    if ref_init.initial_value.is_none() {
                        self.diagnostics.push(
                            Diagnostic::problem(
                                Problem::ConstantMustHaveInitializer,
                                Label::span(node.span(), "Variable declaration"),
                            )
                            .with_context("variable", &node.identifier.to_string()),
                        );
                    }
                }
                // The type resolver leaves a declaration of an undeclared type
                // in this form, after reporting the type (P2008), so that the
                // rest of the library is still checked. Without its type,
                // whether the initializer is complete cannot be judged.
                InitialValueAssignmentKind::LateResolvedType(_) => {}
                InitialValueAssignmentKind::SimpleExpr(_)
                | InitialValueAssignmentKind::StringExpr(_) => {
                    // A constant-expression initializer — normalized to
                    // `Simple` or `String` by xform_fold_initializer_expressions
                    // before semantic rules run, so this is only observable if
                    // that transform failed hard and was reverted. Either way
                    // the declaration carries an initializer, so there is
                    // nothing to diagnose here.
                }
            },
            // Do not care about the following qualifiers
            DeclarationQualifier::Unspecified => {}
            DeclarationQualifier::Retain => {}
            DeclarationQualifier::NonRetain => {}
            DeclarationQualifier::Persistent => {}
            DeclarationQualifier::RetainPersistent => {}
        }

        node.recurse_visit(self)
    }
}

impl<'a> RuleConstantVarsInitialized<'a> {
    /// Validates that a const structure variable has all required fields initialized.
    ///
    /// A const structure is fully initialized if all fields either:
    /// 1. Have a default value in the type definition, OR
    /// 2. Are explicitly initialized in the variable declaration (elements_init)
    fn validate_const_structure_init(
        &mut self,
        node: &VarDecl,
        struct_init: &StructureInitializationDeclaration,
    ) {
        // Look up the structure type in the type environment
        let type_attrs = match self.type_environment.get(&struct_init.type_name) {
            Some(attrs) => attrs,
            None => {
                // Type not found - another rule will catch this error
                return;
            }
        };

        // Extract fields from the structure type
        let fields = match &type_attrs.representation {
            SemanticType::Structure { fields } => fields,
            _ => {
                // Not a structure type - another rule will catch this error
                return;
            }
        };

        // Collect the names of explicitly initialized fields
        let initialized_fields: std::collections::HashSet<_> = struct_init
            .elements_init
            .iter()
            .map(|init| &init.name)
            .collect();

        // Check each field that doesn't have a default
        for field in fields {
            if !field.has_default {
                // This field needs explicit initialization
                if !initialized_fields.iter().any(|name| **name == field.name) {
                    self.diagnostics.push(
                        Diagnostic::problem(
                            Problem::ConstantMustHaveInitializer,
                            Label::span(node.span(), "Constant structure variable"),
                        )
                        .with_context("variable", &node.identifier.to_string())
                        .with_context("field", &field.name.to_string()),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod test {
    use crate::test_helpers::{diagnostic_codes, rule_codes, rule_diagnostics};

    use super::*;

    rule_err!(
        apply_when_const_simple_type_missing_initializer_then_error,
        "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : INT;
END_VAR

END_FUNCTION_BLOCK",
        [Problem::ConstantMustHaveInitializer]
    );

    rule_err!(
        apply_when_const_interface_variable_then_error,
        "
INTERFACE I_Comm
END_INTERFACE

FUNCTION_BLOCK LOGGER
VAR CONSTANT
comm : I_Comm;
END_VAR

END_FUNCTION_BLOCK",
        [Problem::ConstantMustHaveInitializer],
        CompilerOptions {
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        }
    );

    rule_err!(
        apply_when_const_enum_type_missing_initializer_then_error,
        "
TYPE
LOGLEVEL : (CRITICAL) := CRITICAL;
END_TYPE

FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : LOGLEVEL;
END_VAR

END_FUNCTION_BLOCK",
        [Problem::ConstantMustHaveInitializer]
    );

    rule_err!(
        apply_when_const_enum_values_type_missing_initializer_then_error,
        "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : (INFO, WARN);
END_VAR

END_FUNCTION_BLOCK",
        [Problem::ConstantMustHaveInitializer]
    );

    rule_ok!(
        apply_when_const_enum_values_type_has_initializer_then_ok,
        "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : (INFO, WARN) := INFO;
END_VAR

END_FUNCTION_BLOCK"
    );

    rule_ok!(
        apply_when_const_simple_external_type_missing_initializer_then_ok,
        "
TYPE
LOGLEVEL : (CRITICAL) := CRITICAL;
END_TYPE

FUNCTION_BLOCK LOGGER
VAR_EXTERNAL CONSTANT
ResetCounterValue : LOGLEVEL;
END_VAR

END_FUNCTION_BLOCK"
    );

    rule_ok!(
        apply_when_const_simple_has_initializer_then_ok,
        "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : INT := 1;
END_VAR

END_FUNCTION_BLOCK"
    );

    // Tests for const structure initialization

    rule_ok!(
        apply_when_const_struct_all_fields_have_defaults_then_ok,
        "
TYPE
    Point : STRUCT
        x : INT := 0;
        y : INT := 0;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK MAIN
VAR CONSTANT
    origin : Point;
END_VAR
END_FUNCTION_BLOCK"
    );

    rule_ok!(
        apply_when_const_struct_missing_defaults_but_explicitly_initialized_then_ok,
        "
TYPE
    Point : STRUCT
        x : INT;
        y : INT;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK MAIN
VAR CONSTANT
    origin : Point := (x := 10, y := 20);
END_VAR
END_FUNCTION_BLOCK"
    );

    rule_ok!(
        apply_when_const_struct_partial_defaults_with_remaining_initialized_then_ok,
        "
TYPE
    Point : STRUCT
        x : INT := 0;
        y : INT;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK MAIN
VAR CONSTANT
    origin : Point := (y := 20);
END_VAR
END_FUNCTION_BLOCK"
    );

    #[test]
    fn apply_when_const_struct_missing_initialization_for_field_without_default_then_error() {
        let program = "
TYPE
    Point : STRUCT
        x : INT;
        y : INT;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK MAIN
VAR CONSTANT
    origin : Point := (x := 10);
END_VAR
END_FUNCTION_BLOCK";

        let diagnostics = rule_diagnostics(apply, program, &CompilerOptions::default());

        assert_eq!(
            diagnostic_codes(&diagnostics),
            [Problem::ConstantMustHaveInitializer.code()]
        );
        // The error names the missing field 'y'.
        assert!(diagnostics[0].described.iter().any(|s| s.contains("y")));
    }

    #[test]
    fn apply_when_const_struct_no_defaults_and_no_initialization_then_error() {
        let program = "
TYPE
    Point : STRUCT
        x : INT;
        y : INT;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK MAIN
VAR CONSTANT
    origin : Point;
END_VAR
END_FUNCTION_BLOCK";

        let codes = rule_codes(apply, program, &CompilerOptions::default());

        // One for each of the x and y fields.
        assert_eq!(codes, [Problem::ConstantMustHaveInitializer.code(); 2]);
    }

    // Non-constant structures don't require initialization
    rule_ok!(
        apply_when_non_const_struct_missing_initialization_then_ok,
        "
TYPE
    Point : STRUCT
        x : INT;
        y : INT;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK MAIN
VAR
    origin : Point;
END_VAR
END_FUNCTION_BLOCK"
    );

    // When a nested structure's type has all fields with defaults,
    // the outer struct field should be considered as having a default
    rule_ok!(
        apply_when_const_nested_struct_inner_has_all_defaults_then_ok,
        "
TYPE
    Inner : STRUCT
        a : INT := 0;
        b : INT := 0;
    END_STRUCT;
    Outer : STRUCT
        inner : Inner;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK MAIN
VAR CONSTANT
    myOuter : Outer;
END_VAR
END_FUNCTION_BLOCK"
    );

    // When a nested structure's type has fields without defaults,
    // the outer const should require initialization
    rule_err!(
        apply_when_const_nested_struct_inner_missing_defaults_then_error,
        "
TYPE
    Inner : STRUCT
        a : INT;
        b : INT;
    END_STRUCT;
    Outer : STRUCT
        inner : Inner;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK MAIN
VAR CONSTANT
    myOuter : Outer;
END_VAR
END_FUNCTION_BLOCK",
        [Problem::ConstantMustHaveInitializer]
    );

    // Test deeply nested structures where all fields have defaults
    rule_ok!(
        apply_when_const_deeply_nested_struct_all_have_defaults_then_ok,
        "
TYPE
    Level3 : STRUCT
        value : INT := 42;
    END_STRUCT;
    Level2 : STRUCT
        inner : Level3;
    END_STRUCT;
    Level1 : STRUCT
        inner : Level2;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK MAIN
VAR CONSTANT
    deepNested : Level1;
END_VAR
END_FUNCTION_BLOCK"
    );

    rule_err_at!(
        apply_when_const_array_type_missing_initializer_then_error,
        "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : ARRAY[1..10] OF INT;
END_VAR

END_FUNCTION_BLOCK",
        Problem::ConstantMustHaveInitializer,
        "ResetCounterValue"
    );

    rule_ok!(
        apply_when_const_array_type_has_initializer_then_ok,
        "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : ARRAY[1..3] OF INT := [1, 2, 3];
END_VAR

END_FUNCTION_BLOCK"
    );

    rule_ok!(
        apply_when_const_inline_subrange_has_initializer_then_ok,
        "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : INT(0..15) := 3;
END_VAR

END_FUNCTION_BLOCK"
    );

    rule_ok!(
        apply_when_inline_subrange_initialized_and_never_written_then_ok,
        "
FUNCTION_BLOCK LOGGER
VAR
ResetCounterValue : INT(0..15) := 3;
END_VAR

END_FUNCTION_BLOCK"
    );

    rule_err_at!(
        apply_when_const_inline_subrange_missing_initializer_then_error,
        "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : INT(0..15);
END_VAR

END_FUNCTION_BLOCK",
        Problem::ConstantMustHaveInitializer,
        "ResetCounterValue"
    );

    rule_err_at!(
        apply_when_const_named_subrange_missing_initializer_then_error,
        "
TYPE
COUNTER : INT(0..15);
END_TYPE

FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : COUNTER;
END_VAR

END_FUNCTION_BLOCK",
        Problem::ConstantMustHaveInitializer,
        "ResetCounterValue"
    );

    // A constant of an undeclared type reaches the rules still unresolved;
    // the type resolver reports the type, and this rule adds nothing. Run
    // through the whole analysis, since resolving the types fails here.

    /// Diagnostic codes of the whole analysis of `program`.
    fn analysis_codes(program: &str) -> Vec<String> {
        let options = CompilerOptions {
            allow_top_level_var_global: true,
            ..CompilerOptions::default()
        };
        let lib =
            ironplc_parser::parse_program(program, &ironplc_dsl::core::FileId::default(), &options)
                .unwrap();
        match crate::stages::analyze(&[&lib], &options) {
            Ok((_library, context)) => context
                .diagnostics()
                .iter()
                .map(|d| d.code.clone())
                .collect(),
            Err(errors) => errors.iter().map(|d| d.code.clone()).collect(),
        }
    }

    #[test]
    fn apply_when_const_undeclared_type_without_initializer_then_only_undeclared_type() {
        let codes = analysis_codes(
            "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
ResetCounterValue : UNDECLARED;
END_VAR
END_FUNCTION_BLOCK",
        );
        assert_eq!(vec![Problem::UndeclaredUnknownType.code()], codes);
    }

    #[test]
    fn apply_when_const_undeclared_type_with_members_then_only_undeclared_type() {
        let codes = analysis_codes(
            "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
Version : ST_Undeclared := (iMajor := 0, sVersion := '0.5.0');
END_VAR
END_FUNCTION_BLOCK",
        );
        assert_eq!(vec![Problem::UndeclaredUnknownType.code()], codes);
    }

    #[test]
    fn apply_when_const_undeclared_type_with_value_then_only_undeclared_type() {
        let codes = analysis_codes(
            "
FUNCTION_BLOCK LOGGER
VAR CONSTANT
Level : UNDECLARED := Red;
END_VAR
END_FUNCTION_BLOCK",
        );
        assert_eq!(vec![Problem::UndeclaredUnknownType.code()], codes);
    }

    #[test]
    fn apply_when_global_const_undeclared_type_with_members_then_only_undeclared_type() {
        let codes = analysis_codes(
            "
VAR_GLOBAL CONSTANT
Version : ST_Undeclared := (iMajor := 0, sVersion := '0.5.0');
END_VAR",
        );
        assert_eq!(vec![Problem::UndeclaredUnknownType.code()], codes);
    }

    #[test]
    fn apply_when_configuration_const_undeclared_type_with_members_then_only_undeclared_type() {
        let codes = analysis_codes(
            "
CONFIGURATION config
VAR_GLOBAL CONSTANT
Version : ST_Undeclared := (iMajor := 0);
END_VAR
RESOURCE res ON PLC
TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
PROGRAM plc_task_instance WITH plc_task : main;
END_RESOURCE
END_CONFIGURATION

PROGRAM main
END_PROGRAM",
        );
        assert_eq!(vec![Problem::UndeclaredUnknownType.code()], codes);
    }
}
