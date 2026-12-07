//! Semantic rule that each member of a structure or function block instance
//! initializer names a field of the type it initializes.
//!
//! The fields of a structure are the ones its `STRUCT` declares. The fields
//! of a function block instance are the block's variables, including those
//! it inherits through `EXTENDS`. The rule checks every structure and
//! instance initializer [`crate::initializer_walk`] reaches: of a variable,
//! of a structure field's default, of a structure `TYPE` declared from
//! another, a member of another such initializer, and an element of an
//! array of structures.
//!
//! A field selection that names no field (`v.missing`) is a different
//! mistake, which `rule_use_declared_field` reports.
//!
//! See section 2.3.3.1.
//!
//! ## Passes
//!
//! ```ignore
//! TYPE
//!    Item : STRUCT a : DINT; b : DINT; END_STRUCT;
//! END_TYPE
//!
//! PROGRAM main
//!    VAR
//!       one : Item := (a := 1);
//!       many : ARRAY[1..2] OF Item := [(b := 2), (a := 3)];
//!    END_VAR
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! TYPE
//!    Item : STRUCT a : DINT; b : DINT; END_STRUCT;
//! END_TYPE
//!
//! PROGRAM main
//!    VAR
//!       one : Item := (missing := 1);
//!    END_VAR
//! END_PROGRAM
//! ```
use std::collections::HashSet;

use ironplc_dsl::{
    common::*,
    core::{FileId, Located},
    diagnostic::{Diagnostic, Label},
    type_id::TypeId,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

use crate::{
    initializer_walk::{run_initializer_rule, InitializerChecks},
    result::SemanticResult,
    semantic_context::SemanticContext,
    string_similarity::find_closest_match,
    type_environment::TypeEnvironment,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_initializer_rule(
        context.types(),
        RuleInitializerFieldDeclared {
            types: context.types(),
            diagnostics: Vec::new(),
            reported: HashSet::new(),
        },
        lib,
    )
}

struct RuleInitializerFieldDeclared<'a> {
    types: &'a TypeEnvironment,
    diagnostics: Vec<Diagnostic>,
    /// Where each name already reported is. The analyzer expands a repeated
    /// array element (`2((missing := 1))`) into one copy for each element
    /// it covers, each at the span the program wrote, so the same name is
    /// reached more than once. A `SourceSpan` compares equal to every other,
    /// so the position is kept instead.
    reported: HashSet<(FileId, usize, usize)>,
}

impl InitializerChecks for RuleInitializerFieldDeclared<'_> {
    /// Reports `member` when the structure or function block `record` has
    /// no field of the name it gives. A type with no fields is not this
    /// rule's to report.
    fn member(&mut self, record: TypeId, member: &StructureElementInit) {
        let Some(fields) = self.types.field_names(record) else {
            return;
        };
        if fields.contains(&&member.name) {
            return;
        }
        let span = member.name.span();
        if !self
            .reported
            .insert((span.file_id.clone(), span.start, span.end))
        {
            return;
        }

        let suggestion = find_closest_match(
            member.name.original(),
            fields.iter().map(|field| field.original().as_str()),
        );
        let mut diagnostic = Diagnostic::problem(
            Problem::InitializerFieldNotFound,
            Label::span(span, "Undefined field"),
        )
        .with_context_id("field", &member.name);
        if let Some(record) = self.types.name_of(record) {
            diagnostic = diagnostic.with_context("type", &record.to_string());
        }
        if let Some(suggestion) = suggestion {
            diagnostic = diagnostic.with_context("did you mean", &suggestion);
        }
        self.diagnostics.push(diagnostic);
    }

    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

#[cfg(test)]
mod tests {
    use crate::test_helpers::{fb_inheritance_options, rule_diagnostics};
    use ironplc_parser::options::CompilerOptions;
    use ironplc_problems::Problem;

    /// A structure `Item`, a structure `Outer` holding an `Item`, an array
    /// type of `Item`, and a function block `Block` with an input and an
    /// output.
    const TYPES: &str = "
TYPE
  Item : STRUCT a : DINT; b : DINT; END_STRUCT;
  Outer : STRUCT inner : Item; END_STRUCT;
  Items : ARRAY[1..2] OF Item;
END_TYPE

FUNCTION_BLOCK Block
  VAR_INPUT x : DINT; END_VAR
  VAR_OUTPUT y : DINT; END_VAR
END_FUNCTION_BLOCK
";

    /// [`TYPES`] and a program `main` whose variables are `vars`.
    fn program(vars: &str) -> String {
        format!(
            "{TYPES}
PROGRAM main
  VAR
    {vars}
  END_VAR
END_PROGRAM"
        )
    }

    // ---------------------------------------------------------------------
    // A member that names no field, in each place an initializer can be.
    // ---------------------------------------------------------------------

    rule_err_at!(
        apply_when_structure_initializer_names_no_field_then_error,
        &program("one : Item := (missing := 1);"),
        Problem::InitializerFieldNotFound,
        "missing"
    );

    rule_err_at!(
        apply_when_nested_structure_initializer_names_no_field_then_error,
        &program("nest : Outer := (inner := (missing := 1));"),
        Problem::InitializerFieldNotFound,
        "missing"
    );

    rule_err_at!(
        apply_when_function_block_initializer_names_no_field_then_error,
        &program("fb : Block := (missing := 1);"),
        Problem::InitializerFieldNotFound,
        "missing"
    );

    rule_err_at!(
        apply_when_array_element_names_no_field_then_error,
        &program("many : ARRAY[1..2] OF Item := [(a := 1), (missing := 2)];"),
        Problem::InitializerFieldNotFound,
        "missing"
    );

    rule_err_at!(
        /// A repetition is expanded into an element for each it covers; the
        /// name is reported once, where the program wrote it.
        apply_when_repeated_array_element_names_no_field_then_one_error,
        &program("many : Items := [2((missing := 1))];"),
        Problem::InitializerFieldNotFound,
        "missing"
    );

    rule_err_at!(
        apply_when_structure_field_default_names_no_field_then_error,
        "
TYPE
  Item : STRUCT a : DINT; END_STRUCT;
  Holder : STRUCT item : Item := (missing := 1); END_STRUCT;
END_TYPE",
        Problem::InitializerFieldNotFound,
        "missing"
    );

    rule_err_at!(
        apply_when_type_declared_from_structure_names_no_field_then_error,
        "
TYPE
  Item : STRUCT a : DINT; END_STRUCT;
  Named : Item := (missing := 1);
END_TYPE",
        Problem::InitializerFieldNotFound,
        "missing"
    );

    rule_err_at!(
        apply_when_array_type_default_element_names_no_field_then_error,
        "
TYPE
  Item : STRUCT a : DINT; END_STRUCT;
  Items : ARRAY[1..2] OF Item := [(missing := 1)];
END_TYPE",
        Problem::InitializerFieldNotFound,
        "missing"
    );

    rule_err!(
        apply_when_two_members_name_no_field_then_two_errors,
        &program("one : Item := (a := 1, c := 2, d := 3);"),
        [Problem::InitializerFieldNotFound; 2]
    );

    #[test]
    fn apply_when_name_close_to_field_then_suggests_field() {
        let diagnostics = rule_diagnostics(
            super::apply,
            &program("one : Item := (aa := 1);"),
            &CompilerOptions::default(),
        );

        assert_eq!(diagnostics.len(), 1);
        let described = &diagnostics[0].described;
        assert!(described.contains(&"field=aa".to_owned()), "{described:?}");
        assert!(described.contains(&"type=Item".to_owned()), "{described:?}");
        assert!(
            described.contains(&"did you mean=a".to_owned()),
            "{described:?}"
        );
    }

    // ---------------------------------------------------------------------
    // A member that names a field.
    // ---------------------------------------------------------------------

    rule_ok!(
        apply_when_every_member_names_a_field_then_ok,
        &program(
            "one : Item := (b := 1, A := 2);
    nest : Outer := (inner := (a := 1));
    many : Items := [(a := 1), 1((b := 2))];
    fb : Block := (x := 1, y := 2);"
        )
    );

    // The examples of `docs/reference/compiler/problems/P4109.rst`.
    const DOCUMENTED_TYPES: &str = "
TYPE
  Motor : STRUCT
    speed : INT;
    running : BOOL;
  END_STRUCT;
END_TYPE
";

    /// [`DOCUMENTED_TYPES`] and a program `main` whose variable is `var`.
    fn documented(var: &str) -> String {
        format!(
            "{DOCUMENTED_TYPES}
PROGRAM main
  VAR
    {var}
  END_VAR
END_PROGRAM"
        )
    }

    rule_err_at!(
        apply_when_documented_failing_example_then_error,
        &documented("pump : Motor := (sped := 100);"),
        Problem::InitializerFieldNotFound,
        "sped"
    );

    rule_ok!(
        apply_when_documented_fixed_example_then_ok,
        &documented("pump : Motor := (speed := 100);")
    );

    rule_err_at!(
        apply_when_documented_failing_array_example_then_error,
        &documented("pumps : ARRAY [1..2] OF Motor := [(speed := 100), (rpm := 50)];"),
        Problem::InitializerFieldNotFound,
        "rpm"
    );

    rule_ok!(
        apply_when_documented_fixed_array_example_then_ok,
        &documented("pumps : ARRAY [1..2] OF Motor := [(speed := 100), (speed := 50)];")
    );

    rule_ok!(
        apply_when_function_block_initializer_names_inherited_field_then_ok,
        "
FUNCTION_BLOCK Base
  VAR_INPUT inherited : DINT; END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK Derived EXTENDS Base
  VAR_INPUT own : DINT; END_VAR
END_FUNCTION_BLOCK

PROGRAM main
  VAR
    d : Derived := (inherited := 1, own := 2);
  END_VAR
END_PROGRAM",
        fb_inheritance_options()
    );
}
