//! Semantic rule that gates a `VAR_IN_OUT CONSTANT` block behind
//! `--allow-in-out-constant`.
//!
//! IEC 61131-3 has no qualifier on a `VAR_IN_OUT` block: `CONSTANT` may
//! qualify a `VAR`, `VAR_GLOBAL` or `VAR_EXTERNAL` block, but an in-out
//! parameter is always one the POU may write. TwinCAT and CODESYS add
//! `VAR_IN_OUT CONSTANT`, a parameter passed like a `VAR_IN_OUT` that the
//! POU may only read.
//!
//! Per ADR-0040 the grammar recognizes the superset unconditionally:
//! `CONSTANT` is already a keyword, so there is nothing to demote, and the
//! illegality is visible only in the parsed structure, which this rule
//! checks. It reports each block once, at its first parameter.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! FUNCTION F : INT
//! VAR_IN_OUT CONSTANT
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
//! VAR_IN_OUT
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
    if options.allow_in_out_constant {
        return Ok(());
    }

    run_rule(
        RuleInOutConstant {
            reported: Vec::new(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleInOutConstant {
    /// The blocks already reported, so that a block of several parameters
    /// is reported once.
    reported: Vec<BlockId>,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleInOutConstant {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleInOutConstant {
    type Value = ();

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<Self::Value, Infallible> {
        if node.is_in_out_constant() && !self.reported.contains(&node.block) {
            self.diagnostics.push(Diagnostic::problem(
                Problem::InOutConstantNotAllowed,
                Label::span(node.identifier.span(), "VAR_IN_OUT CONSTANT parameter"),
            ));
            self.reported.push(node.block);
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_in_out_constant: true,
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        }
    }

    fn opts_methods_only() -> CompilerOptions {
        CompilerOptions {
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        }
    }

    const FUNCTION_SOURCE: &str = "
FUNCTION F : INT
VAR_IN_OUT CONSTANT
x : INT;
y : INT;
END_VAR
F := x + y;
END_FUNCTION";

    const METHOD_SOURCE: &str = "
FUNCTION_BLOCK FB_A
METHOD M : INT
VAR_IN_OUT CONSTANT
x : INT;
END_VAR
M := x;
END_METHOD
END_FUNCTION_BLOCK";

    // Two parameters in one block are reported once.
    rule_err!(
        apply_when_function_has_in_out_constant_and_flag_disabled_then_one_error,
        FUNCTION_SOURCE,
        [Problem::InOutConstantNotAllowed]
    );

    rule_ok!(
        apply_when_function_has_in_out_constant_and_flag_enabled_then_ok,
        FUNCTION_SOURCE,
        opts_flag()
    );

    rule_err!(
        apply_when_method_has_in_out_constant_and_flag_disabled_then_error,
        METHOD_SOURCE,
        [Problem::InOutConstantNotAllowed],
        opts_methods_only()
    );

    rule_ok!(
        apply_when_method_has_in_out_constant_and_flag_enabled_then_ok,
        METHOD_SOURCE,
        opts_flag()
    );

    rule_err!(
        apply_when_function_block_has_in_out_constant_and_flag_disabled_then_error,
        "
FUNCTION_BLOCK FB_A
VAR_IN_OUT CONSTANT
x : INT;
END_VAR
VAR_OUTPUT
y : INT;
END_VAR
y := x;
END_FUNCTION_BLOCK",
        [Problem::InOutConstantNotAllowed]
    );

    // A plain VAR_IN_OUT and a VAR CONSTANT are standard syntax.
    rule_ok!(
        apply_when_in_out_or_var_constant_then_never_flagged,
        "
FUNCTION F : INT
VAR_IN_OUT
x : INT;
END_VAR
VAR CONSTANT
k : INT := 1;
END_VAR
F := x + k;
END_FUNCTION"
    );

    rule_err_at!(
        apply_when_function_has_in_out_constant_then_label_is_first_parameter,
        FUNCTION_SOURCE,
        Problem::InOutConstantNotAllowed,
        "x"
    );
}
