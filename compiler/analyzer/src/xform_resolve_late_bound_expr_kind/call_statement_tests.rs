//! Tests of what a call statement `F(args);` is: the call of a function or
//! the invocation of a function block instance (REQ-CB-analyzer-071), and
//! of the flag that gates a call of a function (REQ-CB-analyzer-072).

use ironplc_dsl::common::*;
use ironplc_dsl::core::{FileId, Id};
use ironplc_dsl::textual::*;
use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::test_helpers::parse_and_resolve_types_with_options;

const FUNCTIONS: &str = "
FUNCTION F_T : BOOL
VAR_INPUT s : STRING; END_VAR
F_T := TRUE;
END_FUNCTION
FUNCTION Split : INT
VAR_INPUT x : INT; y : INT; END_VAR
VAR_OUTPUT high : INT; END_VAR
high := x;
Split := y;
END_FUNCTION
FUNCTION_BLOCK FB_Count
VAR_INPUT s : STRING; END_VAR
END_FUNCTION_BLOCK";

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_function_call_statement: true,
        ..CompilerOptions::default()
    }
}

/// Each statement of the program `main` in `source`, after analysis: the
/// function a statement calls and its arguments, or the instance it
/// invokes.
fn statements(source: &str) -> Vec<String> {
    let source = format!("{FUNCTIONS}\n{source}");
    let (library, _) = parse_and_resolve_types_with_options(&source, &options());
    let program = library
        .elements
        .iter()
        .find_map(|element| match element {
            LibraryElementKind::ProgramDeclaration(program) if program.name == Id::from("main") => {
                Some(program)
            }
            _ => None,
        })
        .unwrap();
    let FunctionBlockBodyKind::Statements(body) = &program.body else {
        panic!("main has statements");
    };
    body.body
        .iter()
        .map(|stmt| match stmt {
            StmtKind::FunctionCall(stmt) => {
                let args: Vec<String> = stmt
                    .call
                    .param_assignment
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                format!("function {}({})", stmt.call.name, args.join(", "))
            }
            StmtKind::FbCall(call) => format!("instance {}", call.instance),
            other => format!("{other:?}"),
        })
        .collect()
}

#[spec_test(REQ_CB_analyzer_071)]
fn apply_when_statement_names_function_then_function_call() {
    let statements = statements(
        "PROGRAM main
F_T('x');
END_PROGRAM",
    );

    assert_eq!(statements, ["function F_T(s := 'x')"]);
}

#[spec_test(REQ_CB_analyzer_071)]
fn apply_when_function_call_statement_names_arguments_then_bound_in_declaration_order() {
    let statements = statements(
        "PROGRAM main
VAR h : INT; END_VAR
Split(high => h, y := 2, x := 1);
END_PROGRAM",
    );

    assert_eq!(statements, ["function Split(x := 1, y := 2, high => h)"]);
}

#[spec_test(REQ_CB_analyzer_071)]
fn apply_when_statement_names_standard_function_then_function_call() {
    let statements = statements(
        "PROGRAM main
VAR x : INT; END_VAR
ABS(x);
END_PROGRAM",
    );

    assert_eq!(statements, ["function ABS(IN := x)"]);
}

#[spec_test(REQ_CB_analyzer_071)]
fn apply_when_variable_has_function_name_then_instance_invocation() {
    let statements = statements(
        "PROGRAM main
VAR F_T : FB_Count; END_VAR
F_T(s := 'x');
END_PROGRAM",
    );

    assert_eq!(statements, ["instance F_T"]);
}

#[spec_test(REQ_CB_analyzer_071)]
fn apply_when_statement_names_no_function_then_instance_invocation() {
    let statements = statements(
        "PROGRAM main
Undeclared('x');
END_PROGRAM",
    );

    assert_eq!(statements, ["instance Undeclared"]);
}

/// The problem codes of analyzing `F_T('x');` in a program under `dialect`.
fn dialect_codes(dialect: Dialect) -> Vec<String> {
    let source = format!(
        "{FUNCTIONS}
PROGRAM main
F_T('x');
END_PROGRAM"
    );
    let options = CompilerOptions::from_dialect(dialect);
    let library = ironplc_parser::parse_program(&source, &FileId::default(), &options).unwrap();
    let (_, context) = crate::stages::analyze(&[&library], &options).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|d| d.code.clone())
        .collect()
}

#[spec_test(REQ_CB_analyzer_072)]
#[rstest]
#[case(Dialect::Codesys)]
#[case(Dialect::TwinCat)]
fn analyze_when_dialect_sets_flag_then_function_call_statement_ok(#[case] dialect: Dialect) {
    assert!(dialect_codes(dialect).is_empty());
}

#[spec_test(REQ_CB_analyzer_072)]
#[rstest]
#[case(Dialect::Iec61131_3Ed2)]
#[case(Dialect::Iec61131_3Ed3)]
#[case(Dialect::Rusty)]
fn analyze_when_dialect_does_not_set_flag_then_p4111(#[case] dialect: Dialect) {
    assert_eq!(dialect_codes(dialect), ["P4113"]);
}
