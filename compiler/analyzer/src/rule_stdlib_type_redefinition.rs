//! Semantic rule that checks for user-defined types that have the same name
//! as standard library types.
//!
//! Standard library types (TON, TOF, TP, CTU, CTD, CTUD, R_TRIG, F_TRIG, RS, SR)
//! are built into the language and cannot be redefined by users. With
//! `allow_int_counter_names`, neither can CTU_INT, CTD_INT and CTUD_INT.
//!
//! The type environment says which names are standard function blocks: it
//! registers them before any declaration and keeps the first type a name is
//! given, so the type a standard block's name resolves to records which
//! standard block it is (`TypeAttributes::standard_block`), whatever a
//! program declares with that name.
//!
//! ## Fails
//!
//! ```ignore
//! FUNCTION_BLOCK TON  // Error: TON is a stdlib type
//!    VAR_INPUT
//!       value : INT;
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
    type_environment::TypeEnvironment,
};
use ironplc_parser::options::CompilerOptions;

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleStdlibTypeRedefinition {
            types: context.types(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleStdlibTypeRedefinition<'a> {
    types: &'a TypeEnvironment,
    diagnostics: Vec<Diagnostic>,
}

impl RuleStdlibTypeRedefinition<'_> {
    /// Whether `name` is the name of a standard function block.
    fn is_standard_block(&self, name: &TypeName) -> bool {
        self.types
            .get(name)
            .is_some_and(|attributes| attributes.standard_block.is_some())
    }
}

impl Visitor<Infallible> for RuleStdlibTypeRedefinition<'_> {
    type Value = ();

    fn visit_function_block_declaration(
        &mut self,
        node: &FunctionBlockDeclaration,
    ) -> Result<(), Infallible> {
        if self.is_standard_block(&node.name) {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::StdlibTypeRedefinition,
                    Label::span(node.name.span(), "User-defined function block"),
                )
                .with_context_type("name", &node.name),
            );
        }
        node.recurse_visit(self)
    }
}

impl DiagnosticVisitor for RuleStdlibTypeRedefinition<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::diagnostic_codes;
    use crate::test_helpers::rule_diagnostics;

    #[test]
    fn apply_when_user_defines_ton_then_err() {
        // User tries to define a function block named TON
        let program = "
FUNCTION_BLOCK TON
VAR_INPUT
value : INT;
END_VAR
END_FUNCTION_BLOCK";

        let err = rule_diagnostics(apply, program, &CompilerOptions::default());
        assert_eq!(
            diagnostic_codes(&err),
            [Problem::StdlibTypeRedefinition.code()]
        );
    }

    #[test]
    fn apply_when_user_defines_ton_in_other_case_then_err() {
        let program = "
FUNCTION_BLOCK Ton
VAR_INPUT
value : INT;
END_VAR
END_FUNCTION_BLOCK";

        let err = rule_diagnostics(apply, program, &CompilerOptions::default());
        assert_eq!(
            diagnostic_codes(&err),
            [Problem::StdlibTypeRedefinition.code()]
        );
    }

    #[test]
    fn apply_when_user_defines_custom_fb_then_ok() {
        // User defines a custom function block with a non-stdlib name
        let program = "
FUNCTION_BLOCK MY_CUSTOM_FB
VAR_INPUT
value : INT;
END_VAR
END_FUNCTION_BLOCK";

        let diagnostics = rule_diagnostics(apply, program, &CompilerOptions::default());

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn apply_when_user_defines_r_trig_then_err() {
        // R_TRIG is a stdlib type
        let program = "
FUNCTION_BLOCK R_TRIG
VAR_INPUT
clk : BOOL;
END_VAR
END_FUNCTION_BLOCK";

        let err = rule_diagnostics(apply, program, &CompilerOptions::default());
        assert_eq!(
            diagnostic_codes(&err),
            [Problem::StdlibTypeRedefinition.code()]
        );
    }

    #[test]
    fn apply_when_user_defines_ctu_int_and_flag_off_then_ok() {
        let program = "
FUNCTION_BLOCK CTU_INT
VAR_INPUT
cu : BOOL;
END_VAR
END_FUNCTION_BLOCK";

        let diagnostics = rule_diagnostics(apply, program, &CompilerOptions::default());

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn apply_when_user_defines_ctu_int_and_flag_on_then_err() {
        let program = "
FUNCTION_BLOCK CTU_INT
VAR_INPUT
cu : BOOL;
END_VAR
END_FUNCTION_BLOCK";
        let options = CompilerOptions {
            allow_int_counter_names: true,
            ..CompilerOptions::default()
        };

        let err = rule_diagnostics(apply, program, &options);
        assert_eq!(
            diagnostic_codes(&err),
            [Problem::StdlibTypeRedefinition.code()]
        );
    }

    rule_err_at!(
        apply_when_user_defines_ton_then_error_at_name,
        "
FUNCTION_BLOCK TON
VAR_INPUT
value : INT;
END_VAR
END_FUNCTION_BLOCK",
        Problem::StdlibTypeRedefinition,
        "TON"
    );
}
