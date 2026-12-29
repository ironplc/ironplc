//! Semantic rule that the CODESYS/TwinCAT `BIT` type (`--allow-bit-type`) is
//! the type of a structure or union member or of a function block's
//! variable, and of nothing else. A union is a structure declaration whose
//! members overlap, so its members are allowed with a structure's.
//!
//! A `BIT` takes one bit of the byte it shares with the `BIT` members declared
//! next to it. CODESYS and Beckhoff document it as valid only for the members
//! of a structure and the variables of a function block, and Beckhoff
//! documents a pointer or reference to a `BIT`, and an array of `BIT`, as
//! invalid. This rule reports `BIT` anywhere else a type is named: the
//! variables of a program, a function or a method, a global, a function's
//! return type, a type alias, an array's element type, and the target of a
//! `POINTER TO`, `REFERENCE TO` or `REF_TO`.
//!
//! A `BIT` written once is reported once. Each variable declared with a named
//! reference type (`TYPE RB : REFERENCE TO BIT`) holds a copy of the type's
//! target, span and all, so the visitor can meet the one `BIT` once per such
//! variable as well as in the type declaration.
//!
//! `ADR` and `SIZEOF` of a `BIT` member name no type, and are accepted:
//! TcUnit takes `ADR` of one (TwinCAT warns, C0355).
//!
//! See REQ-BIT-analyzer-010 in `specs/design/bit-data-type.md`.
//!
//! ## Passes
//!
//! ```ignore
//! TYPE Flags : STRUCT ready : BIT; busy : BIT; END_STRUCT END_TYPE
//! FUNCTION_BLOCK FB VAR_INPUT enable : BIT; END_VAR END_FUNCTION_BLOCK
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main VAR b : BIT; END_VAR END_PROGRAM   (* P2050 *)
//! ```
use std::convert::Infallible;

use ironplc_dsl::{
    common::{
        FunctionBlockDeclaration, InitialValueAssignmentKind, Library, StructureElementDeclaration,
        TypeName, VarDecl,
    },
    core::{Located, SourceSpan},
    diagnostic::{Diagnostic, Label},
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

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
    // Without the flag `BIT` is not a type, and is a name a program may give
    // its own type.
    if !options.allow_bit_type {
        return Ok(());
    }
    run_rule(
        RuleBitTypePlacement {
            allowed: Vec::new(),
            reported: Vec::new(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleBitTypePlacement {
    /// The spans of the `BIT` names that are the whole type of a structure
    /// member or of a function block's variable.
    allowed: Vec<SourceSpan>,
    /// The spans of the `BIT` names already reported, so that a copy of one
    /// is not reported again.
    reported: Vec<SourceSpan>,
    diagnostics: Vec<Diagnostic>,
}

impl RuleBitTypePlacement {
    /// Records `init` as an allowed place when it declares just a `BIT`.
    fn allow(&mut self, init: &InitialValueAssignmentKind) {
        let type_name = match init {
            InitialValueAssignmentKind::Simple(simple) => &simple.type_name,
            InitialValueAssignmentKind::LateResolvedType(late) => &late.type_name,
            _ => return,
        };
        if is_bit(type_name) {
            self.allowed.push(type_name.span());
        }
    }
}

fn is_bit(type_name: &TypeName) -> bool {
    type_name.id.lower_case == "bit"
}

impl DiagnosticVisitor for RuleBitTypePlacement {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleBitTypePlacement {
    type Value = ();

    fn visit_function_block_declaration(
        &mut self,
        node: &FunctionBlockDeclaration,
    ) -> Result<Self::Value, Infallible> {
        // Only the block's own variables: a method's are not the block's.
        node.variables
            .iter()
            .for_each(|var: &VarDecl| self.allow(&var.initializer));
        node.recurse_visit(self)
    }

    fn visit_structure_element_declaration(
        &mut self,
        node: &StructureElementDeclaration,
    ) -> Result<Self::Value, Infallible> {
        self.allow(&node.init);
        node.recurse_visit(self)
    }

    fn visit_type_name(&mut self, node: &TypeName) -> Result<Self::Value, Infallible> {
        let span = node.span();
        if is_bit(node) && !self.allowed.contains(&span) && !self.reported.contains(&span) {
            self.reported.push(span.clone());
            self.diagnostics.push(Diagnostic::problem(
                Problem::BitTypeNotAllowedHere,
                Label::span(span, "BIT type"),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_parser::options::Dialect;
    use spec_test_macro::spec_test;

    fn options() -> CompilerOptions {
        CompilerOptions::from_dialect(Dialect::TwinCat)
    }

    rule_ok!(
        #[spec_test(REQ_BIT_analyzer_010)]
        apply_when_structure_member_then_ok,
        "TYPE S1 : STRUCT b : BIT; c : BIT; x : INT; END_STRUCT END_TYPE",
        options()
    );

    rule_ok!(
        #[spec_test(REQ_BIT_analyzer_010)]
        apply_when_union_member_then_ok,
        "TYPE U : UNION i : BOOL; b : BIT; w : BYTE; END_UNION END_TYPE",
        options()
    );

    rule_ok!(
        #[spec_test(REQ_BIT_analyzer_010)]
        apply_when_function_block_variables_then_ok,
        "FUNCTION_BLOCK FB
VAR_INPUT i : BIT; END_VAR
VAR_OUTPUT o : BIT; END_VAR
VAR v : BIT := 1; END_VAR
END_FUNCTION_BLOCK",
        options()
    );

    rule_ok!(
        #[spec_test(REQ_BIT_analyzer_012)]
        apply_when_adr_and_sizeof_of_member_then_ok,
        "FUNCTION_BLOCK FB
VAR v : BIT; p : POINTER TO BYTE; n : UDINT; END_VAR
p := ADR(v);
n := SIZEOF(v);
END_FUNCTION_BLOCK",
        options()
    );

    rule_ok!(
        apply_when_flag_off_and_user_type_named_bit_then_ok,
        "TYPE bit : BOOL; END_TYPE
PROGRAM main VAR b : bit; END_VAR END_PROGRAM",
        CompilerOptions::default()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_program_variable_then_p2050,
        "PROGRAM main VAR b : BIT; END_VAR END_PROGRAM",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_function_variable_then_p2050,
        "FUNCTION F : INT VAR_INPUT b : BIT; END_VAR F := 0; END_FUNCTION",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_function_return_type_then_p2050,
        "FUNCTION F : BIT F := TRUE; END_FUNCTION",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_method_variable_then_p2050,
        "FUNCTION_BLOCK FB
METHOD M VAR b : BIT; END_VAR END_METHOD
END_FUNCTION_BLOCK",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_global_then_p2050,
        "VAR_GLOBAL g : BIT; END_VAR",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_type_alias_then_p2050,
        "TYPE MyBit : BIT; END_TYPE",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_array_of_bit_member_then_p2050,
        "TYPE S1 : STRUCT a : ARRAY[0..7] OF BIT; END_STRUCT END_TYPE",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_pointer_to_bit_variable_then_p2050,
        "FUNCTION_BLOCK FB VAR p : POINTER TO BIT; END_VAR END_FUNCTION_BLOCK",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_reference_to_bit_variable_then_p2050,
        "FUNCTION_BLOCK FB VAR r : REFERENCE TO BIT; END_VAR END_FUNCTION_BLOCK",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    /// The CODESYS dialect enables `REF_TO` as well as `BIT`.
    fn codesys_options() -> CompilerOptions {
        CompilerOptions::from_dialect(Dialect::Codesys)
    }

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        apply_when_ref_to_bit_variable_then_p2050,
        "FUNCTION_BLOCK FB VAR r : REF_TO BIT; END_VAR END_FUNCTION_BLOCK",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        codesys_options()
    );

    // Each variable declared with a named reference type holds a copy of
    // the type's target, so these programs visit the one `BIT` three times.
    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        #[spec_test(REQ_BIT_analyzer_013)]
        apply_when_named_reference_to_bit_used_twice_then_p2050_once,
        "TYPE RB : REFERENCE TO BIT; END_TYPE
FUNCTION_BLOCK FB VAR r : RB; q : RB; END_VAR END_FUNCTION_BLOCK",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        options()
    );

    rule_err_at!(
        #[spec_test(REQ_BIT_analyzer_011)]
        #[spec_test(REQ_BIT_analyzer_013)]
        apply_when_named_ref_to_bit_used_twice_then_p2050_once,
        "TYPE RB : REF_TO BIT; END_TYPE
FUNCTION_BLOCK FB VAR r : RB; q : RB; END_VAR END_FUNCTION_BLOCK",
        Problem::BitTypeNotAllowedHere,
        "BIT",
        codesys_options()
    );
}
