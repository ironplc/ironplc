//! Semantic rule that gates a `VAR_INPUT CONSTANT` block behind
//! `--allow-input-constant` (P4126).
//!
//! IEC 61131-3 lets a `VAR_INPUT` block be qualified `RETAIN` or
//! `NON_RETAIN` only. TwinCAT and CODESYS add `VAR_INPUT CONSTANT`, an input
//! that takes its value from the caller, or from its initial value when the
//! caller gives none, and that the POU may only read.
//!
//! Per ADR-0040 the grammar recognizes the superset unconditionally:
//! `CONSTANT` is already a keyword, so there is nothing to demote, and the
//! illegality is visible only in the parsed structure, which this rule
//! checks. It reports each block once, at its first input.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! FUNCTION F : INT
//! VAR_INPUT CONSTANT
//!     x : INT;
//! END_VAR
//!     F := x;
//! END_FUNCTION
//! ```
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION F : INT
//! VAR_INPUT
//!     x : INT;
//! END_VAR
//!     F := x;
//! END_FUNCTION
//! ```
use ironplc_dsl::{
    common::{BlockId, VarDecl},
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
    lib: &ironplc_dsl::common::Library,
    _context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    if options.allow_input_constant {
        return Ok(());
    }
    run_rule(
        RuleInputConstant {
            last_reported: None,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleInputConstant {
    /// The block reported last, so that a block of several inputs, which are
    /// visited one after another, is reported once.
    last_reported: Option<BlockId>,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleInputConstant {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleInputConstant {
    type Value = ();

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<Self::Value, Infallible> {
        if node.is_input_constant() && self.last_reported != Some(node.block) {
            self.diagnostics.push(Diagnostic::problem(
                Problem::InputConstantNotAllowed,
                Label::span(node.identifier.span(), "VAR_INPUT CONSTANT input"),
            ));
            self.last_reported = Some(node.block);
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(allow_input_constant: bool) -> CompilerOptions {
        CompilerOptions {
            allow_input_constant,
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        }
    }

    /// Two inputs in one block and one in another.
    const FUNCTION_SOURCE: &str = "
FUNCTION F : INT
VAR_INPUT CONSTANT
x : INT;
y : INT := 1;
END_VAR
VAR_INPUT CONSTANT
z : INT;
END_VAR
F := x + y + z;
END_FUNCTION";

    /// One block in a function block, one in its method.
    const FUNCTION_BLOCK_SOURCE: &str = "
FUNCTION_BLOCK FB_A
VAR_INPUT CONSTANT
k : INT;
END_VAR
METHOD M : INT
VAR_INPUT CONSTANT
x : INT;
END_VAR
M := x + k;
END_METHOD
END_FUNCTION_BLOCK";

    const PROGRAM_SOURCE: &str = "
PROGRAM main
VAR_INPUT CONSTANT
k : INT;
END_VAR
END_PROGRAM";

    rule_err!(
        apply_when_function_has_input_constant_and_flag_disabled_then_error_each_block,
        FUNCTION_SOURCE,
        [Problem::InputConstantNotAllowed; 2],
        opts(false)
    );

    rule_err!(
        apply_when_function_block_and_method_have_input_constant_and_flag_disabled_then_error_each,
        FUNCTION_BLOCK_SOURCE,
        [Problem::InputConstantNotAllowed; 2],
        opts(false)
    );

    rule_err!(
        apply_when_program_has_input_constant_and_flag_disabled_then_error,
        PROGRAM_SOURCE,
        [Problem::InputConstantNotAllowed],
        opts(false)
    );

    rule_ok!(
        apply_when_function_has_input_constant_and_flag_enabled_then_ok,
        FUNCTION_SOURCE,
        opts(true)
    );

    rule_ok!(
        apply_when_function_block_and_method_have_input_constant_and_flag_enabled_then_ok,
        FUNCTION_BLOCK_SOURCE,
        opts(true)
    );

    rule_ok!(
        apply_when_program_has_input_constant_and_flag_enabled_then_ok,
        PROGRAM_SOURCE,
        opts(true)
    );

    // The qualifiers IEC 61131-3 allows, and a VAR CONSTANT, need no flag.
    rule_ok!(
        apply_when_retentive_input_or_var_constant_then_never_flagged,
        "
FUNCTION_BLOCK FB_A
VAR_INPUT RETAIN
x : INT;
END_VAR
VAR_INPUT
y : INT;
END_VAR
VAR CONSTANT
k : INT := 1;
END_VAR
END_FUNCTION_BLOCK",
        opts(false)
    );

    rule_err_at!(
        apply_when_program_has_input_constant_then_label_is_input,
        PROGRAM_SOURCE,
        Problem::InputConstantNotAllowed,
        "k"
    );
}
