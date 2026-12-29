//! Semantic rule that gates a library prefix on a type name
//! (`TcUnit.FB_TestSuite`, `BROTLib.E_Blink`) or on a function call
//! (`Tc2_Math.LTRUNC(x)`) behind `--allow-qualified-names`.
//!
//! IEC 61131-3 Edition 2 names a type or a function by its bare identifier;
//! TwinCAT and CODESYS let a name carry the library it comes from. The parser
//! has no access to the compiler options, so it accepts the prefix
//! unconditionally and, per ADR-0040 rule 3, this post-parse rule enforces
//! the flag. A call records its prefix once the analyzer knows the call is a
//! call of a function (`xform_resolve_late_bound_expr_kind`). Whether the
//! prefix names the library that declares the name is
//! `rule_qualified_name_library`'s to report.
//!
//! ## Fails (without the flag)
//!
//! ```ignore
//! FUNCTION_BLOCK FB_Test EXTENDS TcUnit.FB_TestSuite
//! END_FUNCTION_BLOCK
//!
//! PROGRAM main
//! VAR x : LREAL; END_VAR
//!     x := Tc2_Math.LTRUNC(2.5);
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::TypeName,
    diagnostic::{Diagnostic, Label},
    textual::Function,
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
    if options.allow_qualified_names {
        return Ok(());
    }

    run_rule(
        RuleQualifiedNameAllowed {
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleQualifiedNameAllowed {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleQualifiedNameAllowed {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleQualifiedNameAllowed {
    type Value = ();

    fn visit_type_name(&mut self, node: &TypeName) -> Result<Self::Value, Infallible> {
        if let Some(prefix) = node.prefix.first() {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::QualifiedTypeNameNotAllowed,
                    Label::span(prefix.span.clone(), "Library prefix"),
                )
                .with_context_id("type", &node.id),
            );
        }
        node.recurse_visit(self)
    }

    fn visit_function(&mut self, node: &Function) -> Result<Self::Value, Infallible> {
        if let Some(prefix) = &node.qualifier {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::QualifiedFunctionNameNotAllowed,
                    Label::span(prefix.span.clone(), "Library prefix"),
                )
                .with_context_id("function", &node.name),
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
            allow_qualified_names: true,
            ..CompilerOptions::default()
        }
    }

    const SOURCE: &str = "
FUNCTION_BLOCK FB_Test
VAR
    suite : TcUnit.FB_TestSuite;
END_VAR
END_FUNCTION_BLOCK";

    rule_err!(
        apply_when_qualified_type_name_and_flag_disabled_then_error,
        SOURCE,
        [Problem::QualifiedTypeNameNotAllowed]
    );

    rule_ok!(
        apply_when_qualified_type_name_and_flag_enabled_then_ok,
        SOURCE,
        opts_flag()
    );

    // The label points at the prefix, not at the whole name.
    rule_err_at!(
        apply_when_qualified_variable_type_then_label_names_the_prefix,
        "
PROGRAM main
VAR
    x : BROTLib.E_Blink;
END_VAR
END_PROGRAM",
        Problem::QualifiedTypeNameNotAllowed,
        "BROTLib"
    );

    // A prefix of more than one level is reported once, at its first level.
    rule_err_at!(
        apply_when_two_level_prefix_and_flag_disabled_then_label_names_first_level,
        "
PROGRAM main
VAR
    h : SysFile.SysTypes.RTS_IEC_HANDLE;
END_VAR
END_PROGRAM",
        Problem::QualifiedTypeNameNotAllowed,
        "SysFile"
    );

    // The type of a `Lib.Type.value` carries the prefix as well.
    rule_err!(
        apply_when_dotted_value_has_library_prefix_then_error,
        "
PROGRAM main
VAR
    s : INT;
END_VAR
    CASE s OF
        BROTLib.E_Blink.slow: ;
    END_CASE;
END_PROGRAM",
        [Problem::QualifiedTypeNameNotAllowed]
    );

    // An alias of an elementary type keeps the prefix it was written with.
    rule_err!(
        apply_when_elementary_alias_has_library_prefix_then_error,
        "
TYPE T_Count : INT; END_TYPE
PROGRAM main
VAR
    n : BROTLib.T_Count;
END_VAR
END_PROGRAM",
        [Problem::QualifiedTypeNameNotAllowed]
    );

    const CALL_SOURCE: &str = "
FUNCTION F : LREAL
VAR_INPUT a : LREAL; END_VAR
F := a;
END_FUNCTION
PROGRAM main
VAR
    x : LREAL;
END_VAR
    x := Lib.F(a := 2.5);
END_PROGRAM";

    rule_err!(
        apply_when_function_call_has_library_prefix_and_flag_disabled_then_error,
        CALL_SOURCE,
        [Problem::QualifiedFunctionNameNotAllowed]
    );

    rule_ok!(
        apply_when_function_call_has_library_prefix_and_flag_enabled_then_ok,
        CALL_SOURCE,
        opts_flag()
    );

    // The label points at the prefix, not at the whole call.
    rule_err_at!(
        apply_when_function_call_has_library_prefix_then_label_names_the_prefix,
        CALL_SOURCE,
        Problem::QualifiedFunctionNameNotAllowed,
        "Lib"
    );

    // A prefixed call that is an argument of another call is reported too.
    rule_err!(
        apply_when_prefixed_call_is_an_argument_then_error,
        "
FUNCTION F : LREAL
VAR_INPUT a : LREAL; END_VAR
F := a;
END_FUNCTION
PROGRAM main
VAR
    x : LREAL;
END_VAR
    x := F(Lib.F(2.5));
END_PROGRAM",
        [Problem::QualifiedFunctionNameNotAllowed]
    );

    // A method call on an instance is not a prefixed function call, even
    // when the method has a function's name.
    rule_ok!(
        apply_when_method_call_on_instance_then_never_flagged,
        "
FUNCTION F : LREAL
VAR_INPUT a : LREAL; END_VAR
F := a;
END_FUNCTION
FUNCTION_BLOCK FB_Calc
METHOD F : LREAL
VAR_INPUT a : LREAL; END_VAR
F := a;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    x : LREAL;
    Lib : FB_Calc;
END_VAR
    x := Lib.F(a := 2.5);
END_PROGRAM",
        CompilerOptions {
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        }
    );

    rule_ok!(
        apply_when_type_name_has_no_prefix_then_never_flagged,
        "
PROGRAM main
VAR
    x : INT;
END_VAR
END_PROGRAM"
    );
}
