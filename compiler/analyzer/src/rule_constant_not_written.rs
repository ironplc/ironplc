//! Semantic rule that a variable declared `CONSTANT` is not written, and
//! that nothing could write it.
//!
//! A write is found and resolved to its declaration by the same collector
//! that decides which variables are never written (see
//! `specs/design/constant-variable-inference.md`). The rule reports the
//! statements that write (P4064): an assignment, a `FOR` control variable, an
//! output binding, an argument bound to a `VAR_IN_OUT` parameter that is not
//! `CONSTANT`, a call of a function-block instance that sets its inputs, and
//! a member a function-block instance initializer sets. It also reports taking
//! the address with `REF` or `ADR` (P4119), since a write through the
//! address cannot be ruled out. A write the collector cannot resolve to one
//! declaration is not reported.
//!
//! A `VAR_INPUT CONSTANT` input takes its value from the caller, so an
//! instance initializer may set it, as a call may. Any other write of it is
//! reported, an assignment through the instance (`fb.k := 3`) included.
//!
//! ## Passes
//!
//! ```ignore
//! PROGRAM main
//! VAR CONSTANT
//!     k : INT := 1;
//! END_VAR
//! VAR
//!     x : INT;
//! END_VAR
//!     x := k;
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//! VAR CONSTANT
//!     k : INT := 1;
//! END_VAR
//!     k := 2;
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::*,
    core::Located,
    diagnostic::{Diagnostic, Label},
};
use ironplc_problems::Problem;

use crate::{
    result::SemanticResult,
    semantic_context::SemanticContext,
    write_collector::{collect, WriteKind},
};
use ironplc_parser::options::CompilerOptions;

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    let writes = collect(lib, &context.types, &context.functions, &context.symbols).written;

    // The qualifier that counts is the one of the declaration the write
    // reaches: a write through a plain `VAR_EXTERNAL` is allowed even when
    // another unit declares the same global `VAR_EXTERNAL CONSTANT`.
    let diagnostics: Vec<Diagnostic> = writes
        .sites
        .iter()
        .filter_map(|site| {
            let (problem, label) = reported(site.kind)?;
            let declared = context
                .symbols
                .resolve_variable(&site.name, &site.declaration)
                .declared()?;
            // An instance initializer is where the caller may set a
            // `VAR_INPUT CONSTANT` for good (REQ-CVI-analyzer-056).
            let sets_input = site.kind == WriteKind::MemberInitializer
                && declared.variable_type == Some(VariableType::Input);
            (declared.is_constant() && !sets_input).then(|| {
                Diagnostic::problem(problem, Label::span(site.name.span(), label))
                    .with_context_id("variable", &site.name)
                    .with_secondary(Label::span(declared.span.clone(), "Declared CONSTANT"))
            })
        })
        .collect();

    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(diagnostics)
    }
}

/// The problem a write of this kind to a constant is, and what its label
/// says: a statement or an instance initializer that changes the variable,
/// or an address through which it may be changed. `None` for a kind that
/// does not change the variable.
fn reported(kind: WriteKind) -> Option<(Problem, &'static str)> {
    match kind {
        WriteKind::Assignment
        | WriteKind::ForControl
        | WriteKind::OutputBinding
        | WriteKind::InOutArgument
        | WriteKind::InvocationWithInputs
        | WriteKind::MemberInitializer => {
            Some((Problem::ConstantVariableWritten, "Write to a constant"))
        }
        WriteKind::AddressTaken => Some((Problem::ConstantAddressTaken, "Address of a constant")),
        WriteKind::UnboundArgument | WriteKind::Invocation | WriteKind::Other => None,
    }
}

#[cfg(test)]
mod in_out_constant_tests;

#[cfg(test)]
mod input_constant_tests;

#[cfg(test)]
mod tests {
    use ironplc_problems::Problem;

    rule_err!(
        apply_when_assign_to_var_constant_then_error,
        "
PROGRAM main
VAR CONSTANT
    k : INT := 1;
END_VAR
    k := 2;
END_PROGRAM",
        [Problem::ConstantVariableWritten]
    );

    rule_err!(
        apply_when_assign_to_element_of_constant_array_then_error,
        "
PROGRAM main
VAR CONSTANT
    k : ARRAY[1..2] OF INT := [1, 2];
END_VAR
    k[1] := 5;
END_PROGRAM",
        [Problem::ConstantVariableWritten]
    );

    rule_err!(
        apply_when_constant_is_for_control_then_error,
        "
FUNCTION f : INT
VAR CONSTANT
    i : INT := 0;
END_VAR
    FOR i := 1 TO 3 DO
        f := i;
    END_FOR;
END_FUNCTION",
        [Problem::ConstantVariableWritten]
    );

    rule_err!(
        apply_when_constant_is_output_binding_target_then_error,
        "
FUNCTION_BLOCK counter
VAR_OUTPUT
    q : INT;
END_VAR
    q := 1;
END_FUNCTION_BLOCK

PROGRAM main
VAR CONSTANT
    k : INT := 1;
END_VAR
VAR
    c : counter;
END_VAR
    c(q => k);
END_PROGRAM",
        [Problem::ConstantVariableWritten]
    );

    rule_err!(
        apply_when_constant_bound_to_in_out_of_function_block_then_error,
        "
FUNCTION_BLOCK bump
VAR_IN_OUT
    v : INT;
END_VAR
    v := v + 1;
END_FUNCTION_BLOCK

PROGRAM main
VAR CONSTANT
    k : INT := 1;
END_VAR
VAR
    b : bump;
END_VAR
    b(v := k);
END_PROGRAM",
        [Problem::ConstantVariableWritten]
    );

    rule_err!(
        apply_when_assign_to_external_constant_then_error,
        "
PROGRAM main
VAR_EXTERNAL CONSTANT
    limit : INT;
END_VAR
    limit := 5;
END_PROGRAM

CONFIGURATION config
    VAR_GLOBAL CONSTANT
        limit : INT := 10;
    END_VAR
    RESOURCE res ON PLC
        TASK t(INTERVAL := T#100ms, PRIORITY := 1);
        PROGRAM inst WITH t : main;
    END_RESOURCE
END_CONFIGURATION",
        [Problem::ConstantVariableWritten]
    );

    rule_err!(
        apply_when_assign_through_external_constant_to_non_constant_global_then_error,
        "
PROGRAM main
VAR_EXTERNAL CONSTANT
    g : INT;
END_VAR
    g := 5;
END_PROGRAM

CONFIGURATION config
    VAR_GLOBAL
        g : INT := 10;
    END_VAR
    RESOURCE res ON PLC
        TASK t(INTERVAL := T#100ms, PRIORITY := 1);
        PROGRAM inst WITH t : main;
    END_RESOURCE
END_CONFIGURATION",
        [Problem::ConstantVariableWritten]
    );

    rule_ok!(
        apply_when_assign_through_external_while_other_pou_declares_it_external_constant_then_ok,
        "
PROGRAM reader
VAR_EXTERNAL CONSTANT
    g : INT;
END_VAR
VAR
    x : INT;
END_VAR
    x := g;
END_PROGRAM

PROGRAM writer
VAR_EXTERNAL
    g : INT;
END_VAR
    g := 5;
END_PROGRAM

CONFIGURATION config
    VAR_GLOBAL
        g : INT := 10;
    END_VAR
    RESOURCE res ON PLC
        TASK t(INTERVAL := T#100ms, PRIORITY := 1);
        PROGRAM r WITH t : reader;
        PROGRAM w WITH t : writer;
    END_RESOURCE
END_CONFIGURATION"
    );

    rule_err!(
        apply_when_instance_initializer_sets_constant_member_then_error,
        "
FUNCTION_BLOCK table
VAR CONSTANT
    k : INT := 1;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR
    t : table := (k := 2);
END_VAR
END_PROGRAM",
        [Problem::ConstantVariableWritten]
    );

    rule_err!(
        apply_when_instance_initializer_sets_inherited_constant_member_then_error,
        "
FUNCTION_BLOCK base
VAR CONSTANT
    k : ARRAY[1..2] OF INT := [1, 2];
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK derived EXTENDS base
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : derived := (k := [3, 4]);
END_VAR
END_PROGRAM",
        [Problem::ConstantVariableWritten],
        crate::test_helpers::fb_inheritance_options()
    );

    rule_err!(
        apply_when_address_of_constant_taken_with_adr_then_error,
        "
PROGRAM main
VAR CONSTANT
    k : INT := 1;
END_VAR
VAR
    p : POINTER TO INT;
END_VAR
    p := ADR(k);
END_PROGRAM",
        [Problem::ConstantAddressTaken],
        ironplc_parser::options::CompilerOptions {
            allow_pointer_to: true,
            allow_adr: true,
            ..ironplc_parser::options::CompilerOptions::default()
        }
    );

    rule_err!(
        apply_when_address_of_constant_taken_with_ref_then_error,
        "
PROGRAM main
VAR CONSTANT
    k : ARRAY[1..2] OF INT := [1, 2];
END_VAR
VAR
    p : REF_TO ARRAY[1..2] OF INT;
END_VAR
    p := REF(k);
END_PROGRAM",
        [Problem::ConstantAddressTaken],
        ironplc_parser::options::CompilerOptions {
            allow_ref_to: true,
            ..ironplc_parser::options::CompilerOptions::default()
        }
    );

    rule_ok!(
        apply_when_address_of_variable_that_is_not_constant_taken_then_ok,
        "
PROGRAM main
VAR
    k : INT := 1;
    p : REF_TO INT;
END_VAR
    p := REF(k);
END_PROGRAM",
        ironplc_parser::options::CompilerOptions {
            allow_ref_to: true,
            ..ironplc_parser::options::CompilerOptions::default()
        }
    );

    rule_ok!(
        apply_when_instance_initializer_sets_member_that_is_not_constant_then_ok,
        "
FUNCTION_BLOCK table
VAR
    k : INT := 1;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR
    t : table := (k := 2);
END_VAR
END_PROGRAM"
    );

    rule_ok!(
        apply_when_constant_only_read_then_ok,
        "
PROGRAM main
VAR CONSTANT
    k : INT := 1;
END_VAR
VAR
    x : INT;
END_VAR
    x := k + 1;
END_PROGRAM"
    );

    rule_ok!(
        apply_when_same_name_is_constant_in_another_pou_then_ok,
        "
FUNCTION f : INT
VAR CONSTANT
    k : INT := 1;
END_VAR
    f := k;
END_FUNCTION

PROGRAM main
VAR
    k : INT;
END_VAR
    k := f();
END_PROGRAM"
    );

    rule_ok!(
        apply_when_constant_passed_to_input_then_ok,
        "
FUNCTION_BLOCK show
VAR_INPUT
    v : INT;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR CONSTANT
    k : INT := 1;
END_VAR
VAR
    s : show;
END_VAR
    s(v := k);
END_PROGRAM"
    );
}
