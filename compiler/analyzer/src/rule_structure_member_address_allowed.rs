//! Semantic rule that gates an incomplete address on an element of a
//! structure (`STRUCT start AT %I* : BOOL; END_STRUCT`) behind
//! `--allow-structure-member-address`.
//!
//! IEC 61131-3:2003 (Annex B) has `structure_element_declaration ::=
//! structure_element_name ':' ...`, with no location, and gives an incomplete
//! address to a variable of a program or function block only. CODESYS
//! documents that an `AT` declaration is not permitted on a structure's
//! member; other toolchains take it. Which dialects enable the extension is
//! defined by the dialect mapping in `options.rs`. The parser always accepts
//! the form (ADR-0040); this rule is what enforces the flag.
//!
//! An element with an incomplete address is an ordinary element, as a
//! variable with one is an ordinary variable: IronPLC reads no I/O
//! configuration that completes the address.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! TYPE
//!     Io : STRUCT
//!         start AT %I* : BOOL;
//!     END_STRUCT;
//! END_TYPE
//! ```
use ironplc_dsl::{
    common::{Library, StructureElementDeclaration},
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
    if options.allow_structure_member_address {
        return Ok(());
    }

    run_rule(
        RuleStructureMemberAddress {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleStructureMemberAddress {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleStructureMemberAddress {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleStructureMemberAddress {
    type Value = ();

    fn visit_structure_element_declaration(
        &mut self,
        node: &StructureElementDeclaration,
    ) -> Result<Self::Value, Infallible> {
        if node.address.is_some() {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::StructureMemberAddressNotAllowed,
                    Label::span(node.name.span(), "Structure element"),
                )
                .with_context_id("element", &node.name),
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
            allow_structure_member_address: true,
            ..CompilerOptions::default()
        }
    }

    const LOCATED: &str = "
TYPE
    Io : STRUCT
        start AT %I* : BOOL;
        count : INT;
    END_STRUCT;
END_TYPE";

    rule_err_at!(
        apply_when_element_has_address_and_flag_disabled_then_error,
        LOCATED,
        Problem::StructureMemberAddressNotAllowed,
        "start"
    );

    rule_ok!(
        apply_when_element_has_address_and_flag_enabled_then_ok,
        LOCATED,
        opts_flag()
    );
}
