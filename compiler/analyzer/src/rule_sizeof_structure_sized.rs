//! Semantic rule that a structure `SIZEOF` is asked the size of has a size
//! that IronPLC knows.
//!
//! This is `SIZEOF` of a value: a variable, a member, an element. `SIZEOF` of
//! a type's name is reported where the name is resolved
//! ([`crate::xform_resolve_sizeof_type`]), before a value has a type. Both
//! take the size, and the reason there is none, from the same place, so a
//! structure's name and a variable of it cannot disagree.
//!
//! See REQ-PTR-analyzer-429 in `specs/design/adr-and-pointer-to.md`.
//!
//! ## Passes
//!
//! ```ignore
//! TYPE Rec : STRUCT a : BYTE; b : DINT; END_STRUCT; END_TYPE
//! PROGRAM main VAR r : Rec; n : UDINT; END_VAR n := SIZEOF(r); END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! TYPE Rec : STRUCT ready : BIT; END_STRUCT; END_TYPE
//! PROGRAM main VAR r : Rec; n : UDINT; END_VAR n := SIZEOF(r); END_PROGRAM
//! ```
use std::convert::Infallible;

use ironplc_dsl::common::Library;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::textual::{Expr, ExprKind, ParamAssignmentKind};
use ironplc_dsl::type_id::TypeId;
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::CompilerOptions;

use crate::{
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    semantic_type::SemanticType,
    xform_resolve_sizeof_type::sizeof_argument,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    // Without the flag `SIZEOF` is a name a program may give its own function.
    if !options.allow_sizeof {
        return Ok(());
    }
    run_rule(
        RuleSizeofStructureSized {
            context,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleSizeofStructureSized<'a> {
    context: &'a SemanticContext,
    diagnostics: Vec<Diagnostic>,
}

impl RuleSizeofStructureSized<'_> {
    /// Why a value of the type `id` has no size: it is a structure without
    /// one, or an array of them.
    fn unsized_part(&self, id: TypeId) -> Option<String> {
        let types = self.context.types();
        match types.get_by_id(id)?.representation {
            SemanticType::Array { .. } => self.unsized_part(types.element_type(id)?),
            SemanticType::Structure { .. } => self.context.structure_size(id).err(),
            _ => None,
        }
    }
}

/// The value whose size `argument` asks for, or `None` for the name of a type.
/// The rules run after a call's argument is bound to its input by name.
fn sized_value(argument: &ParamAssignmentKind) -> Option<&Expr> {
    argument
        .input_expr()
        .filter(|expr| !matches!(expr.kind, ExprKind::TypeName(_)))
}

impl DiagnosticVisitor for RuleSizeofStructureSized<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleSizeofStructureSized<'_> {
    type Value = ();

    fn visit_expr(&mut self, node: &Expr) -> Result<(), Infallible> {
        let reason = sizeof_argument(&node.kind)
            .and_then(sized_value)
            .and_then(|value| value.expr_type.as_ref()?.type_id())
            .and_then(|id| self.unsized_part(id));
        if let Some(reason) = reason {
            self.diagnostics.push(Diagnostic::not_supported(Label::span(
                node.span.clone(),
                format!("SIZEOF of {reason}"),
            )));
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::test_helpers::{rule_codes, rule_diagnostics, NOT_SUPPORTED_CODE};
    use ironplc_parser::options::{CompilerOptions, Dialect};
    use rstest::rstest;

    /// A program with `SIZEOF(value)` in a statement. `Bits` has no size.
    fn sizeof(value: &str) -> String {
        format!(
            "TYPE Rec : STRUCT a : BYTE; b : DINT; END_STRUCT; END_TYPE
             TYPE Bits : STRUCT x : BIT; n : INT; END_STRUCT; END_TYPE
             TYPE Outer : STRUCT bits : Bits; rec : Rec; END_STRUCT; END_TYPE
             TYPE Alias : Bits; END_TYPE
             TYPE List : ARRAY[1..2] OF Bits; END_TYPE
             PROGRAM main
             VAR r : Rec; b : Bits; o : Outer; al : Alias; l : List; p : POINTER TO Bits;
                 rs : ARRAY[1..2] OF Rec; bs : ARRAY[1..2] OF Bits; n : UDINT;
             END_VAR
             n := SIZEOF({value});
             END_PROGRAM"
        )
    }

    fn twincat() -> CompilerOptions {
        CompilerOptions::from_dialect(Dialect::TwinCat)
    }

    #[rstest]
    fn apply_when_value_has_size_then_ok(
        #[values("r", "rs", "rs[1]", "o.rec", "o.rec.b", "b.n", "b.x", "n", "p")] value: &str,
    ) {
        assert!(rule_codes(apply, &sizeof(value), &twincat()).is_empty());
    }

    /// The name is reported where it is resolved.
    #[test]
    fn apply_when_name_of_type_without_size_then_ok() {
        assert!(rule_codes(apply, &sizeof("Bits"), &twincat()).is_empty());
    }

    #[rstest]
    fn apply_when_structure_without_size_then_reason_reported_once(
        #[values("b", "bs", "bs[1]", "o", "o.bits", "al", "l", "p^")] value: &str,
    ) {
        let reported: Vec<_> = rule_diagnostics(apply, &sizeof(value), &twincat())
            .into_iter()
            .map(|problem| (problem.code, problem.primary.message))
            .collect();

        assert_eq!(
            reported,
            [(
                NOT_SUPPORTED_CODE.to_string(),
                "SIZEOF of a BIT member".to_string()
            )]
        );
    }
}
