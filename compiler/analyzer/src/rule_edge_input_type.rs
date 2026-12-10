//! Semantic rule that an `R_EDGE` or `F_EDGE` input is declared `BOOL`.
//!
//! IEC 61131-3 writes an edge input as a `BOOL` input with the qualifier
//! (`edge_declaration`: `var1_list ':' BOOL (R_EDGE | F_EDGE)`), and gives
//! it the meaning of an `R_TRIG` or `F_TRIG` called with the input, whose
//! `CLK` is a `BOOL`. The parser accepts the qualifier after any type name,
//! so that this rule reports the input whose type is another rather than a
//! syntax error. A derived type of `BOOL` is `BOOL` by the time the rule
//! runs, as it is wherever the analyzer checks a type, so it is accepted.
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION_BLOCK Counter
//! VAR_INPUT
//!     pulse : BOOL R_EDGE;
//! END_VAR
//! END_FUNCTION_BLOCK
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! FUNCTION_BLOCK Counter
//! VAR_INPUT
//!     level : INT R_EDGE;    (* P4110: an edge of an INT is no edge *)
//! END_VAR
//! END_FUNCTION_BLOCK
//! ```
use ironplc_dsl::{
    common::{InitialValueAssignmentKind, Library, TypeName, VarDecl},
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
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleEdgeInputType {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleEdgeInputType {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleEdgeInputType {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

/// Whether `initializer`, an edge input's, declares it `BOOL`. A type name
/// the analyzer did not resolve is reported where it is resolved, so it is
/// not reported again here.
fn is_bool(initializer: &InitialValueAssignmentKind) -> bool {
    match initializer {
        InitialValueAssignmentKind::Simple(simple) => simple.type_name == TypeName::from("BOOL"),
        InitialValueAssignmentKind::SimpleExpr(simple) => {
            simple.type_name == TypeName::from("BOOL")
        }
        InitialValueAssignmentKind::LateResolvedType(_) => true,
        InitialValueAssignmentKind::None(_)
        | InitialValueAssignmentKind::String(_)
        | InitialValueAssignmentKind::StringExpr(_)
        | InitialValueAssignmentKind::EnumeratedValues(_)
        | InitialValueAssignmentKind::EnumeratedType(_)
        | InitialValueAssignmentKind::FunctionBlock(_)
        | InitialValueAssignmentKind::FunctionBlockCall(_)
        | InitialValueAssignmentKind::Interface(_)
        | InitialValueAssignmentKind::Subrange(_)
        | InitialValueAssignmentKind::Structure(_)
        | InitialValueAssignmentKind::Array(_)
        | InitialValueAssignmentKind::Reference(_) => false,
    }
}

impl Visitor<Infallible> for RuleEdgeInputType {
    type Value = ();

    fn visit_var_decl(&mut self, node: &VarDecl) -> Result<Self::Value, Infallible> {
        if node.edge.is_some() && !is_bool(&node.initializer) {
            self.diagnostics.push(Diagnostic::problem(
                Problem::EdgeInputNotBool,
                Label::span(node.identifier.span(), "Edge input not declared BOOL"),
            ));
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    rule_ok!(
        apply_when_edge_inputs_bool_then_ok,
        "
FUNCTION_BLOCK Counter
VAR_INPUT
    up : BOOL R_EDGE;
    down : bool F_EDGE;
END_VAR
END_FUNCTION_BLOCK"
    );

    rule_ok!(
        /// A `BOOL` input with no qualifier is no edge input.
        apply_when_input_not_edge_then_ok,
        "
FUNCTION_BLOCK Counter
VAR_INPUT
    level : INT;
END_VAR
END_FUNCTION_BLOCK"
    );

    rule_err!(
        apply_when_edge_input_int_then_p4110,
        "
FUNCTION_BLOCK Counter
VAR_INPUT
    level : INT R_EDGE;
END_VAR
END_FUNCTION_BLOCK",
        [Problem::EdgeInputNotBool]
    );

    rule_err!(
        /// Each edge input of another type is reported, in a program too.
        apply_when_program_edge_inputs_not_bool_then_p4110_for_each,
        "
PROGRAM main
VAR_INPUT
    name : STRING F_EDGE;
    count : DINT R_EDGE;
    ok : BOOL R_EDGE;
END_VAR
END_PROGRAM",
        [Problem::EdgeInputNotBool; 2]
    );

    rule_err!(
        /// A function block type is no `BOOL`.
        apply_when_edge_input_block_then_p4110,
        "
FUNCTION_BLOCK Counter
VAR_INPUT
    timer : TON R_EDGE;
END_VAR
END_FUNCTION_BLOCK",
        [Problem::EdgeInputNotBool]
    );

    rule_ok!(
        /// A derived type of `BOOL` is `BOOL`.
        apply_when_edge_input_derived_bool_then_ok,
        "
TYPE Flag : BOOL; END_TYPE
FUNCTION_BLOCK Counter
VAR_INPUT
    flag : Flag R_EDGE;
END_VAR
END_FUNCTION_BLOCK"
    );

    rule_err!(
        apply_when_edge_input_derived_int_then_p4110,
        "
TYPE Level : INT; END_TYPE
FUNCTION_BLOCK Counter
VAR_INPUT
    level : Level F_EDGE;
END_VAR
END_FUNCTION_BLOCK",
        [Problem::EdgeInputNotBool]
    );
}
