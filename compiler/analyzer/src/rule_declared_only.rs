//! Semantic rule that a program uses no entry IronPLC declares but cannot
//! run.
//!
//! A library definition specifies all of its library's members, including
//! those IronPLC has no operation for. Such an entry names no operation, and
//! its name is declared, so a program that uses it is told why it does not
//! compile rather than that the name does not exist (REQ-BSD-analyzer-011):
//!
//! * a call of a function entry with no operation is P9004;
//! * a variable of a function block entry with no operation is P9001.
//!
//! See `specs/design/base-sets-and-library-definitions.md`, *Entries IronPLC
//! cannot run yet*.
//!
//! ## Fails
//!
//! With a definition whose function `NOT_YET` names no operation:
//!
//! ```ignore
//! PROGRAM main
//! VAR n : INT; END_VAR
//! n := NOT_YET(IN := 1);
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::*,
    core::Located,
    diagnostic::{Diagnostic, Label},
    textual::Function,
    visitor::Visitor,
};
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
};
use ironplc_parser::options::CompilerOptions;

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleDeclaredOnly {
            context,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleDeclaredOnly<'a> {
    context: &'a SemanticContext,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleDeclaredOnly<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleDeclaredOnly<'_> {
    type Value = ();

    fn visit_function(&mut self, node: &Function) -> Result<(), Infallible> {
        // A call of a base set's overload that is left after expression
        // typing selected no implementation, which that pass reports
        // (REQ-BSD-analyzer-032); the overload's own declaration runs nothing.
        let functions = self.context.functions();
        let declared_only = functions.overload(&node.name).is_none()
            && functions
                .get(&node.name)
                .is_some_and(|signature| signature.is_declared_only());
        if declared_only {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::StandardFunctionNotImplemented,
                    Label::span(node.name.span(), "Call of the function"),
                )
                .with_context_id("function", &node.name),
            );
        }
        node.recurse_visit(self)
    }

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
        if let InitialValueAssignmentKind::FunctionBlock(fb) = &node.initializer {
            let declared_only = self
                .context
                .types()
                .get(&fb.type_name)
                .is_some_and(|attributes| attributes.declared_only);
            if declared_only {
                self.diagnostics.push(
                    Diagnostic::problem(
                        Problem::UnsupportedStdLibType,
                        Label::span(node.identifier.span(), "Variable of the function block"),
                    )
                    .with_context_type("function block", &fb.type_name),
                );
            }
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use ironplc_parser::options::{CompilerOptions, Profile};
    use ironplc_problems::Problem;

    use super::apply;
    use crate::test_helpers::{codes, rule_diagnostics_with_definition};

    /// The problem codes the rule reports for a program with `decl` among
    /// its variables and `body` as its body, with the test definition
    /// `IronPLC_Test` activated: its `NOT_YET` and `NOT_YET_FB` name no
    /// operation.
    fn codes_of(decl: &str, body: &str) -> Vec<String> {
        let program = format!("PROGRAM main\nVAR n : INT; {decl} END_VAR\n{body}\nEND_PROGRAM");
        rule_diagnostics_with_definition(
            apply,
            &program,
            &CompilerOptions::from_profile(Profile::TwinCat),
            "IronPLC_Test",
        )
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
    }

    #[test]
    fn apply_when_entries_with_operations_used_then_ok() {
        let found = codes_of("", "n := ABS(n);");

        assert!(found.is_empty(), "{found:?}");
    }

    #[spec_test_macro::spec_test(REQ_BSD_analyzer_011)]
    fn apply_when_function_entry_names_no_operation_then_call_not_implemented() {
        let found = codes_of("", "n := NOT_YET(IN := n);");

        assert_eq!(found, codes(&[Problem::StandardFunctionNotImplemented]));
    }

    #[spec_test_macro::spec_test(REQ_BSD_analyzer_011)]
    fn apply_when_block_entry_names_no_operation_then_variable_unsupported_type() {
        let found = codes_of("later : NOT_YET_FB;", "");

        assert_eq!(found, codes(&[Problem::UnsupportedStdLibType]));
    }
}
