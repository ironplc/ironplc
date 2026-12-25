//! Semantic rule for the `EN` input and the `ENO` output that a function, a
//! function block or a method declares, under the `execution-control`
//! alternative of `--policy-en-eno`.
//!
//! `EN` and `ENO` are keywords (IEC 61131-3:2003, annex C) that name the
//! enable input and output a function or function block may declare: the
//! body runs only while `EN` is `TRUE`, and `ENO` reports whether it ran
//! (2003, 2.5.1.2 and 2.5.2.1a). The standard declares them `BOOL`. Under
//! `execution-control`, lowering gives a function block's `EN` and `ENO`
//! that meaning, so this rule:
//!
//! * reports P4127 for an `EN` input or `ENO` output of a function block
//!   that is not `BOOL`, or a derived type of it;
//! * reports P9999 (`NotImplemented`) for an `EN` input or `ENO` output of a
//!   function or a method, which lowering does not give that meaning yet,
//!   rather than run its body as if they were ordinary variables.
//!
//! Under `ordinary` they are variables like any other, of any type, and the
//! rule reports nothing. A program's `EN` or `ENO`, a local variable named
//! either, and an `EN` output or an `ENO` input are variables like any other
//! under both alternatives; they parse only under
//! `--allow-keywords-as-names`.
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION_BLOCK Count
//! VAR_INPUT
//!     EN : BOOL := TRUE;
//! END_VAR
//! VAR_OUTPUT
//!     ENO : BOOL;
//! END_VAR
//! END_FUNCTION_BLOCK
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! FUNCTION_BLOCK Count
//! VAR_INPUT
//!     EN : INT;            (* P4127 *)
//! END_VAR
//! END_FUNCTION_BLOCK
//!
//! FUNCTION Twice : INT
//! VAR_INPUT
//!     EN : BOOL;           (* P9999 *)
//!     x : INT;
//! END_VAR
//!     Twice := x * 2;
//! END_FUNCTION
//! ```
use ironplc_dsl::{
    common::{FunctionBlockDeclaration, FunctionDeclaration, Library, VarDecl, VariableType},
    core::{Id, Located},
    diagnostic::{Diagnostic, Label},
    oop::MethodDeclaration,
    visitor::Visitor,
};
use ironplc_parser::options::{CompilerOptions, EnEno};
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    result::SemanticResult,
    rule_edge_input_type::is_bool,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    type_environment::TypeEnvironment,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    if options.policy_en_eno == EnEno::Ordinary {
        return Ok(());
    }
    run_rule(
        RuleEnableVariable {
            types: context.types(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleEnableVariable<'a> {
    types: &'a TypeEnvironment,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleEnableVariable<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

/// Each `EN` input and `ENO` output among `variables`, with the text that
/// names which it is.
fn enable_variables(variables: &[VarDecl]) -> impl Iterator<Item = (&VarDecl, &'static str)> {
    let enable = Id::from("EN");
    let enable_out = Id::from("ENO");
    variables.iter().filter_map(move |decl| {
        let name = decl.identifier.symbolic_id()?;
        match decl.var_type {
            VariableType::Input if *name == enable => Some((decl, "Enable input EN")),
            VariableType::Output if *name == enable_out => Some((decl, "Enable output ENO")),
            _ => None,
        }
    })
}

impl RuleEnableVariable<'_> {
    /// Reports each `EN` input and `ENO` output among `variables`, a
    /// function's or a method's, as not implemented.
    fn report_unsupported(&mut self, variables: &[VarDecl]) {
        for (decl, message) in enable_variables(variables) {
            self.diagnostics
                .push(Diagnostic::not_implemented(Label::span(
                    decl.identifier.span(),
                    message,
                )));
        }
    }
}

impl Visitor<Infallible> for RuleEnableVariable<'_> {
    type Value = ();

    fn visit_function_declaration(
        &mut self,
        node: &FunctionDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.report_unsupported(&node.variables);
        node.recurse_visit(self)
    }

    fn visit_function_block_declaration(
        &mut self,
        node: &FunctionBlockDeclaration,
    ) -> Result<Self::Value, Infallible> {
        for (decl, message) in enable_variables(&node.variables) {
            if !is_bool(self.types, &decl.initializer) {
                self.diagnostics.push(Diagnostic::problem(
                    Problem::EnableNotBool,
                    Label::span(
                        decl.identifier.span(),
                        format!("{message} not declared BOOL"),
                    ),
                ));
            }
        }
        node.recurse_visit(self)
    }

    fn visit_method_declaration(
        &mut self,
        node: &MethodDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.report_unsupported(&node.variables);
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::test_helpers::{edition3_options, rule_diagnostics, NOT_IMPLEMENTED_CODE};
    use ironplc_parser::options::{CompilerOptions, EnEno};
    use ironplc_problems::Problem;
    use rstest::rstest;

    /// Options under which `EN` and `ENO` are names anywhere, not only as the
    /// enable input and output.
    fn keywords_as_names_options() -> CompilerOptions {
        CompilerOptions {
            allow_keywords_as_names: true,
            ..CompilerOptions::default()
        }
    }

    /// Options under which a declared `EN` and `ENO` are variables like any
    /// other.
    fn ordinary_options() -> CompilerOptions {
        CompilerOptions {
            policy_en_eno: EnEno::Ordinary,
            ..CompilerOptions::default()
        }
    }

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
        apply_when_function_block_declares_bool_en_and_eno_then_ok,
        "
TYPE Flag : BOOL; END_TYPE
FUNCTION_BLOCK Count
VAR_INPUT
    EN : BOOL := TRUE;
END_VAR
VAR_OUTPUT
    eno : Flag;
END_VAR
END_FUNCTION_BLOCK"
    );

    rule_ok!(
        /// Only an input named `EN` and an output named `ENO` are enable
        /// variables; a local, an `EN` output or an `ENO` input is not.
        apply_when_function_block_has_enable_names_in_other_sections_then_ok,
        "
FUNCTION_BLOCK Count
VAR_INPUT
    eno : INT;
END_VAR
VAR_OUTPUT
    en : INT;
END_VAR
VAR
    enable : BOOL;
END_VAR
END_FUNCTION_BLOCK",
        keywords_as_names_options()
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
END_PROGRAM",
        keywords_as_names_options()
    );

    rule_ok!(
        /// Under `ordinary` they are variables like any other, of any type
        /// and in any POU.
        apply_when_ordinary_and_function_and_block_declare_enable_then_ok,
        "
FUNCTION Twice : INT
VAR_INPUT
    EN : BOOL;
    x : INT;
END_VAR
    Twice := x * 2;
END_FUNCTION
FUNCTION_BLOCK Count
VAR_INPUT
    EN : INT;
END_VAR
END_FUNCTION_BLOCK",
        ordinary_options()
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
    #[case::function_block_en_not_bool(
        "
FUNCTION_BLOCK Count
VAR_INPUT
    EN : INT;
END_VAR
END_FUNCTION_BLOCK",
        CompilerOptions::default(),
        &[(Problem::EnableNotBool.code(), "EN")]
    )]
    // Names compare without regard to case.
    #[case::function_block_lower_case_eno_not_bool(
        "
FUNCTION_BLOCK Count
VAR_OUTPUT
    eno : DINT;
END_VAR
END_FUNCTION_BLOCK",
        CompilerOptions::default(),
        &[(Problem::EnableNotBool.code(), "eno")]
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
        &[(NOT_IMPLEMENTED_CODE, "EN")]
    )]
    // The options that make them names anywhere do not change their meaning
    // as the enable input and output.
    #[case::function_en_input_keywords_as_names(
        "
FUNCTION Twice : INT
VAR_INPUT
    EN : BOOL;
    x : INT;
END_VAR
    Twice := x * 2;
END_FUNCTION",
        keywords_as_names_options(),
        &[(NOT_IMPLEMENTED_CODE, "EN")]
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
        &[(NOT_IMPLEMENTED_CODE, "ENO")]
    )]
    fn apply_when_enable_variable_then_reported_at_each_name(
        #[case] program: &str,
        #[case] options: CompilerOptions,
        #[case] expected: &[(&str, &str)],
    ) {
        let expected: Vec<(String, String)> = expected
            .iter()
            .map(|(code, name)| (code.to_string(), name.to_string()))
            .collect();

        assert_eq!(reported(program, &options), expected);
    }
}
