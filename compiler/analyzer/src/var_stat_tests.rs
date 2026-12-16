//! What analysis says about `VAR_STAT` variables. Only the POU that declares
//! one can name it, and it exists once rather than in each instance or call.

use ironplc_dsl::common::{LibraryElementKind, VariableType};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::stages::analyze;
use crate::test_helpers::diagnostic_codes;

/// A function `Counter` and a block `FB` with a `VAR_STAT` of its own and
/// one in its method `Advance`, with `members` after `Advance` and `body`
/// in the program that calls both.
fn source(members: &str, body: &str) -> String {
    format!(
        "FUNCTION Counter : INT
VAR_STAT count : INT; END_VAR
count := count + 1;
Counter := count;
END_FUNCTION
FUNCTION_BLOCK FB
VAR_STAT shared : INT := 5; END_VAR
METHOD Advance : INT
VAR_STAT calls : UINT := 0; END_VAR
calls := calls + 1;
Advance := shared;
END_METHOD
{members}
shared := shared + 1;
END_FUNCTION_BLOCK
PROGRAM main
VAR fb : FB; r : INT; END_VAR
r := Counter();
r := fb.Advance();
{body}
END_PROGRAM"
    )
}

fn options() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

fn assert_codes(source: &str, expected: &[&str]) {
    let library =
        ironplc_parser::parse_program(source, &FileId::default(), &options()).expect("parses");
    let (_, context) = analyze(&[&library], &options()).expect("analyzes");
    assert_eq!(diagnostic_codes(context.diagnostics()), expected);
}

#[rstest]
#[case::counters("", "")]
#[case::same_name_in_two_methods(
    "METHOD Other VAR_STAT calls : INT; END_VAR calls := 1; END_METHOD",
    ""
)]
fn analyze_when_var_stat_used_in_its_pou_then_no_diagnostics(
    #[case] members: &str,
    #[case] body: &str,
) {
    assert_codes(&source(members, body), &[]);
}

#[rstest]
#[case::from_another_method("METHOD Other calls := 0; END_METHOD", "", "P4007")]
#[case::from_the_caller_of_a_function("", "r := Counter.count;", "P4007")]
#[case::block_variable_through_an_instance("", "r := fb.shared;", "P4084")]
#[case::method_variable_through_an_instance("", "r := fb.calls;", "P4084")]
fn analyze_when_var_stat_named_outside_its_pou_then_diagnostic(
    #[case] members: &str,
    #[case] body: &str,
    #[case] code: &str,
) {
    assert_codes(&source(members, body), &[code]);
}

#[test]
fn analyze_when_var_stat_has_name_of_another_variable_then_diagnostic() {
    let source = "FUNCTION F : INT
VAR count : INT; END_VAR
VAR_STAT count : INT; END_VAR
F := count;
END_FUNCTION";
    assert_codes(source, &["P4014"]);
}

/// A function's `VAR` starts again on every call; its `VAR_STAT` does not.
#[test]
fn analyze_when_function_has_var_stat_then_not_reset_on_call() {
    let source = "FUNCTION F : INT
VAR local : INT := 1; END_VAR
VAR_STAT kept : INT := 1; END_VAR
kept := kept + local;
F := kept;
END_FUNCTION";
    let library =
        ironplc_parser::parse_program(source, &FileId::default(), &options()).expect("parses");
    let (analyzed, context) = analyze(&[&library], &options()).expect("analyzes");
    let completed = crate::xform_resolve_initial_values::apply(analyzed, &context);

    let function = completed
        .elements
        .iter()
        .find_map(|element| match element {
            LibraryElementKind::FunctionDeclaration(function) => Some(function),
            _ => None,
        })
        .expect("function");
    let reset: Vec<(String, VariableType, bool)> = function
        .variables
        .iter()
        .map(|decl| {
            (
                decl.identifier.to_string(),
                decl.var_type.clone(),
                decl.reset_on_call,
            )
        })
        .collect();
    assert_eq!(
        reset,
        [
            ("local".to_string(), VariableType::Var, true),
            ("kept".to_string(), VariableType::VarStat, false),
        ]
    );
}
