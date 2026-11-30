//! Semantic rule that gates a library prefix on a type name
//! (`BROTLib.E_Blink`) behind `--allow-qualified-type-names`.
//!
//! IEC 61131-3 Edition 2 names a type by its bare identifier. TwinCAT and
//! CODESYS let a program write the name of the library that declares the
//! type before it. The parser has no access to the compiler options, so it
//! accepts the prefix wherever a type is referenced and, per ADR-0040 rule 3,
//! this post-parse rule enforces the flag. Whether the prefix names the right
//! library is `rule_type_name_prefix_names_library`'s check, made with or
//! without the flag.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! PROGRAM main
//! VAR
//!     blink : BROTLib.E_Blink;
//! END_VAR
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::TypeName,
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
    if options.allow_qualified_type_names {
        return Ok(());
    }

    run_rule(
        RuleQualifiedTypeNameAllowed {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleQualifiedTypeNameAllowed {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleQualifiedTypeNameAllowed {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleQualifiedTypeNameAllowed {
    type Value = ();

    fn visit_type_name(&mut self, node: &TypeName) -> Result<Self::Value, Infallible> {
        if let Some(qualifier) = &node.qualifier {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::QualifiedTypeNameNotAllowed,
                    Label::span(qualifier.span.clone(), "Library prefix"),
                )
                .with_context("type", &node.id.to_string()),
            );
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts_flag() -> CompilerOptions {
        CompilerOptions {
            allow_qualified_type_names: true,
            ..CompilerOptions::default()
        }
    }

    const SOURCE: &str = "
TYPE E_Blink : (off, slow); END_TYPE
PROGRAM main
VAR
    blink : BROTLib.E_Blink;
END_VAR
END_PROGRAM";

    rule_err!(
        apply_when_prefixed_type_name_and_flag_disabled_then_error,
        SOURCE,
        [Problem::QualifiedTypeNameNotAllowed]
    );

    rule_ok!(
        apply_when_prefixed_type_name_and_flag_enabled_then_ok,
        SOURCE,
        opts_flag()
    );

    rule_err_at!(
        apply_when_prefixed_variable_type_then_label_names_the_prefix,
        SOURCE,
        Problem::QualifiedTypeNameNotAllowed,
        "BROTLib"
    );

    rule_ok!(
        apply_when_type_name_has_no_prefix_then_never_flagged,
        "
TYPE E_Blink : (off, slow); END_TYPE
PROGRAM main
VAR
    blink : E_Blink;
END_VAR
END_PROGRAM"
    );
}
