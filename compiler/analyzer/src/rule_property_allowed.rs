//! Semantic rule that gates a PROPERTY declaration behind
//! `--allow-property` (P4142).
//!
//! The flag is apart from `--allow-fb-inheritance` because some targets have
//! methods, inheritance and interfaces but no `PROPERTY`. Without
//! `--allow-fb-inheritance` no member is allowed, and
//! `rule_pou_member_allowed` reports the property (P4107), so this rule says
//! nothing.
//!
//! Per ADR-0040 the grammar accepts the declaration whether or not the flag
//! is on: whether one is allowed is visible only in the parsed structure.
//!
//! ## Fails (without `--allow-property`)
//!
//! ```ignore
//! FUNCTION_BLOCK FB_Motor
//! VAR
//!     x : INT;
//! END_VAR
//! PROPERTY Speed : INT
//!     GET
//!         Speed := x;
//!     END_GET
//! END_PROPERTY
//! END_FUNCTION_BLOCK
//! ```
use ironplc_dsl::{
    core::Located,
    diagnostic::{Diagnostic, Label},
    oop::PropertyDeclaration,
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
    if options.allow_property || !options.allow_fb_inheritance {
        return Ok(());
    }
    run_rule(
        RulePropertyAllowed {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RulePropertyAllowed {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RulePropertyAllowed {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RulePropertyAllowed {
    type Value = ();

    fn visit_property_declaration(&mut self, node: &PropertyDeclaration) -> Result<(), Infallible> {
        self.diagnostics.push(
            Diagnostic::problem(
                Problem::PropertyNotAllowed,
                Label::span(node.name.span(), "Property declaration"),
            )
            .with_context_id("property", &node.name),
        );
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(allow_property: bool) -> CompilerOptions {
        CompilerOptions {
            allow_fb_inheritance: true,
            allow_program_methods: true,
            allow_property,
            ..CompilerOptions::default()
        }
    }

    const BLOCK: &str = "
FUNCTION_BLOCK FB_Motor
VAR
    x : INT;
END_VAR
METHOD Reset
    x := 0;
END_METHOD
PROPERTY Speed : INT
GET
    Speed := x;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK";

    const PROGRAM: &str = "
PROGRAM main
VAR
    x : INT;
END_VAR
PROPERTY Speed : INT
GET
    Speed := x;
END_GET
END_PROPERTY
    x := 1;
END_PROGRAM";

    rule_err_at!(
        apply_when_block_has_property_without_flag_then_error_at_its_name,
        BLOCK,
        Problem::PropertyNotAllowed,
        "Speed",
        opts(false)
    );

    rule_err!(
        apply_when_program_has_property_without_flag_then_error,
        PROGRAM,
        [Problem::PropertyNotAllowed],
        opts(false)
    );

    rule_ok!(
        apply_when_block_has_property_with_flag_then_ok,
        BLOCK,
        opts(true)
    );

    rule_ok!(
        apply_when_program_has_property_with_flag_then_ok,
        PROGRAM,
        opts(true)
    );

    rule_ok!(
        apply_when_block_has_only_method_without_flag_then_ok,
        "
FUNCTION_BLOCK FB_Motor
VAR
    x : INT;
END_VAR
METHOD Reset
    x := 0;
END_METHOD
END_FUNCTION_BLOCK",
        opts(false)
    );
}
