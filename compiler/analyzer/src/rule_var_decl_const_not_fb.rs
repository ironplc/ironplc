//! Semantic rule that function block instances cannot be
//! declared to be `CONSTANT`
//!
//! See section 2.4.3.
//!
//! ## Fails
//!
//! ```ignore
//! FUNCTION_BLOCK Callee
//!    VAR
//!    END_VAR
//! END_FUNCTION_BLOCK
//!
//! FUNCTION_BLOCK Caller
//!    VAR CONSTANT
//!       FB_INSTANCE : Callee;
//!    END_VAR
//! END_FUNCTION_BLOCK
//! ```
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
};
use ironplc_parser::options::CompilerOptions;

pub fn apply(
    lib: &Library,
    _context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleVarDeclConstIsNotFunctionBlock {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleVarDeclConstIsNotFunctionBlock {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleVarDeclConstIsNotFunctionBlock {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleVarDeclConstIsNotFunctionBlock {
    type Value = ();

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<(), Infallible> {
        if node.is_compile_time_constant() {
            if let InitialValueAssignmentKind::FunctionBlock(fb) = &node.initializer {
                self.diagnostics.push(
                    Diagnostic::problem(
                        Problem::FunctionBlockNotConstant,
                        Label::span(
                            node.identifier.span(),
                            "Declaration of function block instance",
                        ),
                    )
                    .with_context_type("function block", &fb.type_name),
                );
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ironplc_problems::Problem;

    // A VAR_IN_OUT CONSTANT parameter takes an instance from its caller,
    // which the POU may call but not write.
    rule_ok!(
        apply_when_in_out_constant_function_block_then_ok,
        "
FUNCTION_BLOCK Callee

END_FUNCTION_BLOCK

FUNCTION F : INT
VAR_IN_OUT CONSTANT
instance : Callee;
END_VAR
F := 1;
END_FUNCTION",
        ironplc_parser::options::CompilerOptions {
            allow_in_out_constant: true,
            ..ironplc_parser::options::CompilerOptions::default()
        }
    );

    rule_err_at!(
        apply_when_var_init_function_block_is_const_then_error,
        "
FUNCTION_BLOCK Callee

END_FUNCTION_BLOCK
        
FUNCTION_BLOCK Caller
VAR CONSTANT
FB_INSTANCE : Callee;
END_VAR

END_FUNCTION_BLOCK",
        Problem::FunctionBlockNotConstant,
        "FB_INSTANCE"
    );

    rule_ok!(
        apply_when_var_init_function_block_not_const_then_error,
        "
FUNCTION_BLOCK Callee

END_FUNCTION_BLOCK
        
FUNCTION_BLOCK Caller
VAR
FB_INSTANCE : Callee;
END_VAR

END_FUNCTION_BLOCK"
    );
}
