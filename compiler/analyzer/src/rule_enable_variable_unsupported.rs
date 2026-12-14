//! Semantic rule that flags an `EN` input or an `ENO` output declared by a
//! function, a function block or a method as recognized but not yet
//! supported.
//!
//! `EN` and `ENO` are names like any other (IEC 61131-3 does not reserve
//! them, 2003, annex C), but a declared `EN` input and `ENO` output give a
//! function block its enable input and output (2003, 2.5.2.1a): its body runs
//! only while `EN` is `TRUE`, and `ENO` reports whether it ran. Code
//! generation does not give them that meaning yet. Rather than run such a
//! body as if they were ordinary variables, this rule emits a P9999
//! (`NotImplemented`) diagnostic for each. A function and a method are
//! reported too, until the meaning they give the declarations is settled.
//!
//! A program's `EN` or `ENO`, a local variable named either, and an `EN`
//! output or an `ENO` input are ordinary variables, and are not reported.
//!
//! ## Fails
//!
//! ```ignore
//! FUNCTION_BLOCK Count
//! VAR_INPUT
//!     EN : BOOL := TRUE;   (* P9999 *)
//! END_VAR
//! VAR_OUTPUT
//!     ENO : BOOL;          (* P9999 *)
//! END_VAR
//! END_FUNCTION_BLOCK
//! ```
use ironplc_dsl::{
    common::{FunctionBlockDeclaration, FunctionDeclaration, Library, VarDecl, VariableType},
    core::{Id, Located},
    diagnostic::{Diagnostic, Label},
    oop::MethodDeclaration,
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
};

pub fn apply(
    lib: &Library,
    _context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleEnableVariableUnsupported {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleEnableVariableUnsupported {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleEnableVariableUnsupported {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl RuleEnableVariableUnsupported {
    /// Reports each `EN` input and `ENO` output among `variables`.
    fn report(&mut self, variables: &[VarDecl]) {
        let enable = Id::from("EN");
        let enable_out = Id::from("ENO");
        for decl in variables {
            let Some(name) = decl.identifier.symbolic_id() else {
                continue;
            };
            let message = match decl.var_type {
                VariableType::Input if *name == enable => "Enable input EN",
                VariableType::Output if *name == enable_out => "Enable output ENO",
                _ => continue,
            };
            self.diagnostics
                .push(Diagnostic::not_implemented(Label::span(
                    decl.identifier.span(),
                    message,
                )));
        }
    }
}

impl Visitor<Infallible> for RuleEnableVariableUnsupported {
    type Value = ();

    fn visit_function_declaration(
        &mut self,
        node: &FunctionDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.report(&node.variables);
        node.recurse_visit(self)
    }

    fn visit_function_block_declaration(
        &mut self,
        node: &FunctionBlockDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.report(&node.variables);
        node.recurse_visit(self)
    }

    fn visit_method_declaration(
        &mut self,
        node: &MethodDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.report(&node.variables);
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::test_helpers::{edition3_options, rule_diagnostics, NOT_IMPLEMENTED_CODE};
    use ironplc_parser::options::CompilerOptions;
    use rstest::rstest;

    rule_ok!(
        apply_when_function_block_has_no_enable_variables_then_ok,
        "
FUNCTION_BLOCK Count
VAR_INPUT
    inc : INT;
END_VAR
VAR_OUTPUT
    total : INT;
END_VAR
    total := total + inc;
END_FUNCTION_BLOCK"
    );

    rule_ok!(
        /// Only an input named `EN` and an output named `ENO` are enable
        /// variables; a local, an `EN` output or an `ENO` input is not.
        apply_when_function_block_has_enable_names_in_other_sections_then_ok,
        "
FUNCTION_BLOCK Count
VAR_INPUT
    eno : BOOL;
END_VAR
VAR_OUTPUT
    en : BOOL;
END_VAR
VAR
    enable : BOOL;
END_VAR
END_FUNCTION_BLOCK"
    );

    rule_ok!(
        apply_when_program_declares_en_input_and_eno_output_then_ok,
        "
PROGRAM main
VAR_INPUT
    EN : BOOL;
END_VAR
VAR_OUTPUT
    ENO : BOOL;
END_VAR
    ENO := EN;
END_PROGRAM"
    );

    /// The code of each diagnostic the rule reports for `program`, with the
    /// text its label points at.
    fn reported(program: &str, options: &CompilerOptions) -> Vec<(String, String)> {
        rule_diagnostics(apply, program, options)
            .iter()
            .map(|diagnostic| {
                let location = &diagnostic.primary.location;
                (
                    diagnostic.code.clone(),
                    program[location.start..location.end].to_string(),
                )
            })
            .collect()
    }

    #[rstest]
    #[case::function_block_en_input(
        "
FUNCTION_BLOCK Count
VAR_INPUT
    EN : BOOL := TRUE;
END_VAR
END_FUNCTION_BLOCK",
        CompilerOptions::default(),
        &["EN"]
    )]
    // Names compare without regard to case.
    #[case::function_block_lower_case_eno_output(
        "
FUNCTION_BLOCK Count
VAR_OUTPUT
    eno : BOOL;
END_VAR
END_FUNCTION_BLOCK",
        CompilerOptions::default(),
        &["eno"]
    )]
    #[case::function_block_en_and_eno(
        "
FUNCTION_BLOCK Count
VAR_INPUT
    EN : BOOL := TRUE;
    inc : INT;
END_VAR
VAR_OUTPUT
    ENO : BOOL;
END_VAR
END_FUNCTION_BLOCK",
        CompilerOptions::default(),
        &["EN", "ENO"]
    )]
    #[case::function_en_input(
        "
FUNCTION Twice : INT
VAR_INPUT
    EN : BOOL;
    x : INT;
END_VAR
    Twice := x * 2;
END_FUNCTION",
        CompilerOptions::default(),
        &["EN"]
    )]
    #[case::method_eno_output(
        "
FUNCTION_BLOCK Block
METHOD Run : BOOL
VAR_OUTPUT
    ENO : BOOL;
END_VAR
    Run := TRUE;
END_METHOD
END_FUNCTION_BLOCK",
        edition3_options(),
        &["ENO"]
    )]
    fn apply_when_pou_declares_enable_variable_then_not_implemented_at_each_name(
        #[case] program: &str,
        #[case] options: CompilerOptions,
        #[case] names: &[&str],
    ) {
        let expected: Vec<(String, String)> = names
            .iter()
            .map(|name| (NOT_IMPLEMENTED_CODE.to_string(), name.to_string()))
            .collect();

        assert_eq!(reported(program, &options), expected);
    }
}
