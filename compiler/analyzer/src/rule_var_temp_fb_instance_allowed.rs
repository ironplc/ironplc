//! Semantic rule that gates a function block instance declared in
//! `VAR_TEMP` behind `--allow-var-temp-fb-instances`.
//!
//! IEC 61131-3 declares no instance in `VAR_TEMP`: Edition 2's
//! `temp_var_decl` and Edition 3's `Temp_Var_Decls` list no function block
//! declaration. A temporary variable starts again on every execution of its
//! POU, so an instance there would not keep its state. The grammar accepts
//! any declaration in `VAR_TEMP`; per ADR-0040 rule 3, this post-parse rule
//! enforces the flag.
//!
//! A function's instance is `P4054`'s or `P4124`'s to report, in `VAR_TEMP`
//! or not, so this rule does not look inside a function, unless
//! `--allow-function-fb-instances` lets a function declare one: then its
//! `VAR_TEMP` instance needs this flag too, as any other POU's does.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! PROGRAM main
//! VAR_TEMP
//!     counter : Counter;
//! END_VAR
//!     counter();
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::{FunctionDeclaration, InitialValueAssignmentKind, Library, VarDecl, VariableType},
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
    if options.allow_var_temp_fb_instances {
        return Ok(());
    }

    run_rule(
        RuleVarTempFbInstanceAllowed {
            in_functions: options.allow_function_fb_instances,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

const HELP: &str = "Declare the instance in VAR, where it keeps its state, or select a \
                    dialect that supports a function block instance in VAR_TEMP.";

struct RuleVarTempFbInstanceAllowed {
    /// Whether a function's declarations are checked: only when a function
    /// may declare an instance at all.
    in_functions: bool,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleVarTempFbInstanceAllowed {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleVarTempFbInstanceAllowed {
    type Value = ();

    fn visit_function_declaration(
        &mut self,
        node: &FunctionDeclaration,
    ) -> Result<Self::Value, Infallible> {
        if self.in_functions {
            return node.recurse_visit(self);
        }
        Ok(())
    }

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<Self::Value, Infallible> {
        // Type resolution has turned every instance declaration into a
        // function block initializer, so the initializer kind is the test.
        if node.var_type == VariableType::VarTemp {
            if let InitialValueAssignmentKind::FunctionBlock(block) = &node.initializer {
                self.diagnostics.push(
                    Diagnostic::problem(
                        Problem::VarTempFunctionBlockNotAllowed,
                        Label::span(
                            node.identifier.span(),
                            "Function block instance declared in VAR_TEMP",
                        ),
                    )
                    .with_context_type("function block", &block.type_name)
                    .with_help(HELP),
                );
            }
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_var_temp_fb_instances: true,
            ..CompilerOptions::default()
        }
    }

    const PROGRAM: &str = "
FUNCTION_BLOCK Counter
VAR_OUTPUT count : INT; END_VAR
    count := count + 1;
END_FUNCTION_BLOCK

PROGRAM main
VAR_TEMP
    counter : Counter;
END_VAR
    counter();
END_PROGRAM";

    rule_err_at!(
        apply_when_program_var_temp_instance_and_flag_disabled_then_error,
        PROGRAM,
        Problem::VarTempFunctionBlockNotAllowed,
        "counter"
    );

    rule_ok!(
        apply_when_program_var_temp_instance_and_flag_enabled_then_ok,
        PROGRAM,
        opts_flag()
    );

    rule_err_at!(
        apply_when_function_block_var_temp_standard_instance_then_error,
        "
FUNCTION_BLOCK Outer
VAR_TEMP
    timer : TON;
END_VAR
    timer(IN := TRUE, PT := T#1s);
END_FUNCTION_BLOCK",
        Problem::VarTempFunctionBlockNotAllowed,
        "timer"
    );

    rule_err_at!(
        apply_when_method_var_temp_instance_then_error,
        "
FUNCTION_BLOCK Outer
METHOD Run
VAR_TEMP
    timer : TON;
END_VAR
    timer(IN := TRUE, PT := T#1s);
END_METHOD
END_FUNCTION_BLOCK",
        Problem::VarTempFunctionBlockNotAllowed,
        "timer",
        CompilerOptions {
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        }
    );

    rule_ok!(
        apply_when_var_instance_and_var_temp_scalar_then_ok,
        "
FUNCTION_BLOCK Outer
VAR
    timer : TON;
END_VAR
VAR_TEMP
    elapsed : TIME;
END_VAR
    timer(IN := TRUE, PT := T#1s);
    elapsed := timer.ET;
END_FUNCTION_BLOCK"
    );

    // A reference to an instance holds no state of its own.
    rule_ok!(
        apply_when_var_temp_reference_to_instance_then_ok,
        "
FUNCTION_BLOCK Outer
VAR
    timer : TON;
END_VAR
VAR_TEMP
    current : REF_TO TON;
END_VAR
    current := REF(timer);
END_FUNCTION_BLOCK",
        CompilerOptions {
            allow_ref_to: true,
            ..CompilerOptions::default()
        }
    );

    // A function may declare an instance only with
    // --allow-function-fb-instances, and then its VAR_TEMP instance needs
    // this flag too.
    rule_err!(
        apply_when_function_may_declare_instances_and_var_temp_instance_then_p4106,
        "
FUNCTION Delayed : BOOL
VAR_TEMP
    timer : TON;
END_VAR
    Delayed := FALSE;
END_FUNCTION",
        [Problem::VarTempFunctionBlockNotAllowed],
        CompilerOptions {
            allow_function_fb_instances: true,
            ..CompilerOptions::default()
        }
    );

    // P4054 or P4124 reports a function's instance, so this rule does not.
    rule_ok!(
        apply_when_function_var_temp_instance_then_ok,
        "
FUNCTION Delayed : BOOL
VAR_TEMP
    timer : TON;
END_VAR
    Delayed := FALSE;
END_FUNCTION"
    );
}
