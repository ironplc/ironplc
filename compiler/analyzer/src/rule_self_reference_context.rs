//! Semantic rule that `THIS^` and `SUPER^` have something to refer to
//! (OOP extension): `THIS^`, and `THIS` as a value, only inside a function
//! block (its body, its methods, its property accessors), and `SUPER^` only in a function block
//! that `EXTENDS` another.
//!
//! A block whose `EXTENDS` names no function block has no base, but its
//! `SUPER^` is not reported here: `rule_extends_base_declared` reports the
//! base itself, which is the one cause of both.
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION_BLOCK FB_Base
//! VAR x : INT; END_VAR
//! END_FUNCTION_BLOCK
//!
//! FUNCTION_BLOCK FB_A EXTENDS FB_Base
//! METHOD M
//!     THIS^.x := SUPER^.x;
//! END_METHOD
//! END_FUNCTION_BLOCK
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//! VAR x : INT; END_VAR
//!     THIS^.x := 1;
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::FunctionBlockDeclaration,
    core::{Located, SourceSpan},
    diagnostic::{Diagnostic, Label},
    scope::ScopeNode,
    textual::{SelfRefKind, SelfRefVariable, ThisPointer},
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    symbol_environment::{ScopeTracker, SymbolEnvironment},
};

pub fn apply(
    lib: &ironplc_dsl::common::Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleSelfReferenceContext {
            symbols: context.symbols(),
            scope: ScopeTracker::default(),
            in_extending_block: false,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleSelfReferenceContext<'a> {
    symbols: &'a SymbolEnvironment,
    scope: ScopeTracker,
    /// Whether the walk is inside a function block whose source writes an
    /// `EXTENDS` clause, declared or not.
    in_extending_block: bool,
    diagnostics: Vec<Diagnostic>,
}

impl RuleSelfReferenceContext<'_> {
    /// Reports the self reference of `kind`, written `spelling` at `span`,
    /// when it has nothing to refer to.
    fn check(&mut self, kind: SelfRefKind, spelling: &str, span: SourceSpan) {
        let scope = self.scope.current();
        if self.symbols.self_type(&scope, kind).is_some() {
            return;
        }
        // `SUPER^` in a function block that extends nothing differs from
        // a self reference outside any function block.
        let in_block = self.symbols.self_type(&scope, SelfRefKind::This).is_some();
        // A block that writes an `EXTENDS` whose base is not a declared
        // function block is reported at the base (P4088).
        if kind == SelfRefKind::Super && in_block && self.in_extending_block {
            return;
        }
        let reason = if kind == SelfRefKind::Super && in_block {
            "SUPER^ needs a function block that EXTENDS another".to_string()
        } else {
            format!("{spelling} is only valid inside a function block")
        };
        self.diagnostics.push(
            Diagnostic::problem(
                Problem::SelfReferenceWithoutTarget,
                Label::span(span, reason),
            )
            .with_context("reference", &spelling.to_string()),
        );
    }
}

impl DiagnosticVisitor for RuleSelfReferenceContext<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleSelfReferenceContext<'_> {
    type Value = ();

    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn visit_function_block_declaration(
        &mut self,
        node: &FunctionBlockDeclaration,
    ) -> Result<(), Infallible> {
        self.in_extending_block = node.oop.as_ref().is_some_and(|oop| oop.base.is_some());
        let result = node.recurse_visit(self);
        self.in_extending_block = false;
        result
    }

    fn visit_self_ref_variable(&mut self, node: &SelfRefVariable) -> Result<(), Infallible> {
        self.check(node.kind, node.kind.spelling(), node.span());
        Ok(())
    }

    fn visit_this_pointer(&mut self, node: &ThisPointer) -> Result<(), Infallible> {
        self.check(SelfRefKind::This, &node.to_string(), node.span());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn options() -> CompilerOptions {
        CompilerOptions {
            allow_fb_inheritance: true,
            allow_this_pointer: true,
            ..CompilerOptions::default()
        }
    }

    fn codes(program: &str) -> Vec<String> {
        let (library, context) =
            crate::test_helpers::parse_and_resolve_types_with_options(program, &options());
        match apply(&library, &context, &options()) {
            Ok(()) => vec![],
            Err(errors) => errors.iter().map(|e| e.code.clone()).collect(),
        }
    }

    const BASE: &str = "
FUNCTION_BLOCK FB_Base
VAR
    x : INT;
END_VAR
METHOD M
END_METHOD
END_FUNCTION_BLOCK
";

    #[rstest]
    #[case::this_in_body(
        "FUNCTION_BLOCK FB_A\nVAR y : INT; END_VAR\n    THIS^.y := 1;\nEND_FUNCTION_BLOCK"
    )]
    #[case::this_in_method(
        "FUNCTION_BLOCK FB_A\nVAR y : INT; END_VAR\nMETHOD N\n    THIS^.y := 1;\nEND_METHOD\nEND_FUNCTION_BLOCK"
    )]
    #[case::this_as_value(
        "FUNCTION_BLOCK FB_A\nVAR b : BOOL; END_VAR\n    b := THIS = THIS;\nEND_FUNCTION_BLOCK"
    )]
    #[case::super_in_derived_method(
        "FUNCTION_BLOCK FB_A EXTENDS FB_Base\nMETHOD N\n    SUPER^.x := 1;\n    SUPER^.M();\nEND_METHOD\nEND_FUNCTION_BLOCK"
    )]
    #[case::base_body_call_in_derived_body(
        "FUNCTION_BLOCK FB_A EXTENDS FB_Base\n    SUPER^();\nEND_FUNCTION_BLOCK"
    )]
    #[case::base_body_call_in_derived_method(
        "FUNCTION_BLOCK FB_A EXTENDS FB_Base\nMETHOD N\n    SUPER^();\nEND_METHOD\nEND_FUNCTION_BLOCK"
    )]
    #[case::this_in_property_accessor(
        "FUNCTION_BLOCK FB_A\nVAR y : INT; END_VAR\nPROPERTY P : INT\nGET\n    P := THIS^.y;\nEND_GET\nEND_PROPERTY\nEND_FUNCTION_BLOCK"
    )]
    fn apply_when_self_reference_has_target_then_ok(#[case] source: &str) {
        assert!(codes(&format!("{BASE}\n{source}")).is_empty());
    }

    /// The base is reported for itself (P4088), not again at each `SUPER^`.
    #[test]
    fn apply_when_super_in_block_whose_base_is_undeclared_then_ok() {
        assert!(codes(
            "FUNCTION_BLOCK FB_A EXTENDS FB_Missing\nMETHOD N\n    SUPER^.M();\nEND_METHOD\nEND_FUNCTION_BLOCK"
        )
        .is_empty());
    }

    #[rstest]
    #[case::this_in_program("PROGRAM main\nVAR y : INT; END_VAR\n    THIS^.y := 1;\nEND_PROGRAM")]
    #[case::this_in_function("FUNCTION F : INT\n    F := THIS^.x;\nEND_FUNCTION")]
    #[case::this_value_in_program(
        "PROGRAM main\nVAR y : INT; END_VAR\n    y := THIS;\nEND_PROGRAM"
    )]
    #[case::this_value_in_function("FUNCTION F : INT\n    F := THIS;\nEND_FUNCTION")]
    #[case::super_without_base(
        "FUNCTION_BLOCK FB_A\nVAR y : INT; END_VAR\nMETHOD N\n    SUPER^.y := 1;\nEND_METHOD\nEND_FUNCTION_BLOCK"
    )]
    #[case::super_call_without_base(
        "FUNCTION_BLOCK FB_A\nMETHOD N\n    SUPER^.M();\nEND_METHOD\nEND_FUNCTION_BLOCK"
    )]
    #[case::base_body_call_without_base("FUNCTION_BLOCK FB_A\n    SUPER^();\nEND_FUNCTION_BLOCK")]
    #[case::base_body_call_in_program("PROGRAM main\n    SUPER^();\nEND_PROGRAM")]
    fn apply_when_self_reference_has_no_target_then_error(#[case] source: &str) {
        assert_eq!(
            vec![Problem::SelfReferenceWithoutTarget.code().to_string()],
            codes(&format!("{BASE}\n{source}"))
        );
    }

    /// The message of the one diagnostic `source` produces.
    fn message(source: &str) -> String {
        let (library, context) = crate::test_helpers::parse_and_resolve_types_with_options(
            &format!("{BASE}\n{source}"),
            &options(),
        );
        let errors = apply(&library, &context, &options()).unwrap_err();
        assert_eq!(1, errors.len());
        errors[0].primary.message.clone()
    }

    #[rstest]
    #[case::this_in_program(
        "PROGRAM main\nVAR y : INT; END_VAR\n    THIS^.y := 1;\nEND_PROGRAM",
        "THIS^ is only valid inside a function block"
    )]
    #[case::this_value_in_function(
        "FUNCTION F : INT\n    F := THIS;\nEND_FUNCTION",
        "THIS is only valid inside a function block"
    )]
    #[case::super_in_function(
        "FUNCTION F : INT\n    F := SUPER^.x;\nEND_FUNCTION",
        "SUPER^ is only valid inside a function block"
    )]
    #[case::super_without_base(
        "FUNCTION_BLOCK FB_A\nVAR y : INT; END_VAR\nMETHOD N\n    SUPER^.y := 1;\nEND_METHOD\nEND_FUNCTION_BLOCK",
        "SUPER^ needs a function block that EXTENDS another"
    )]
    fn apply_when_self_reference_has_no_target_then_message_names_the_reason(
        #[case] source: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(expected, message(source));
    }
}
