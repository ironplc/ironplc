//! Semantic rule that gates an integer written with its type as the default
//! of a subrange (`INT(1..5) := INT#3`) behind
//! `--allow-typed-subrange-default`.
//!
//! IEC 61131-3:2003 (Annex B) has `subrange_spec_init ::=
//! subrange_specification [':=' signed_integer]`, where a `signed_integer`
//! has no type prefix. Which dialects enable the extension is defined by the
//! dialect mapping in `options.rs`, not restated here. The parser always
//! accepts the form (ADR-0040); this rule is what enforces the flag.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! TYPE
//!     Level : INT(1..5) := INT#3;
//! END_TYPE
//! ```
use ironplc_dsl::{
    common::{IntegerLiteral, Library, SubrangeDeclaration, SubrangeInitialValueAssignment},
    core::Located,
    diagnostic::{Diagnostic, Label},
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
};

pub fn apply(
    lib: &Library,
    _context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    if options.allow_typed_subrange_default {
        return Ok(());
    }

    run_rule(
        RuleTypedSubrangeDefault {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleTypedSubrangeDefault {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleTypedSubrangeDefault {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl RuleTypedSubrangeDefault {
    fn check(&mut self, default: Option<&IntegerLiteral>) {
        let Some(typed) = default.filter(|literal| literal.data_type.is_some()) else {
            return;
        };
        self.diagnostics.push(
            Diagnostic::problem(
                Problem::TypedSubrangeDefaultNotAllowed,
                Label::span(typed.value.value.span(), "Default of the subrange"),
            )
            .with_context("default", &typed.to_string()),
        );
    }
}

impl Visitor<Infallible> for RuleTypedSubrangeDefault {
    type Value = ();

    fn visit_subrange_declaration(
        &mut self,
        node: &SubrangeDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.check(node.default.as_ref());
        node.recurse_visit(self)
    }

    fn visit_subrange_initial_value_assignment(
        &mut self,
        node: &SubrangeInitialValueAssignment,
    ) -> Result<Self::Value, Infallible> {
        self.check(node.initial_value.as_ref());
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_typed_subrange_default: true,
            ..CompilerOptions::default()
        }
    }

    const TYPE_DEFAULT: &str = "
TYPE
    Level : INT(1..5) := INT#3;
END_TYPE";

    const VARIABLE_DEFAULT: &str = "
PROGRAM main
VAR
    level : INT(1..5) := INT#3;
END_VAR
END_PROGRAM";

    rule_err_at!(
        apply_when_type_default_typed_and_flag_disabled_then_error,
        TYPE_DEFAULT,
        Problem::TypedSubrangeDefaultNotAllowed,
        "3"
    );

    rule_err_at!(
        apply_when_variable_default_typed_and_flag_disabled_then_error,
        VARIABLE_DEFAULT,
        Problem::TypedSubrangeDefaultNotAllowed,
        "3"
    );

    rule_err!(
        apply_when_structure_element_default_typed_and_flag_disabled_then_error,
        "
TYPE
    S : STRUCT level : INT(1..5) := INT#3; END_STRUCT;
END_TYPE",
        [Problem::TypedSubrangeDefaultNotAllowed]
    );

    rule_ok!(
        apply_when_type_default_typed_and_flag_enabled_then_ok,
        TYPE_DEFAULT,
        opts_flag()
    );

    rule_ok!(
        apply_when_default_plain_then_never_flagged,
        "
TYPE
    Level : INT(1..5) := 3;
END_TYPE"
    );
}
