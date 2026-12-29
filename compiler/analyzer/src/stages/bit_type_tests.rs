//! The `BIT` data type (`--allow-bit-type`) is a type of its own, stored as a
//! `BOOL` but not one (REQ-BIT-analyzer-002 to REQ-BIT-analyzer-006).

use crate::stages::analyze;
use crate::test_helpers::diagnostic_codes;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

/// The codes of the problems analyzing `program` under `options` reports.
fn analysis_codes(program: &str, options: &CompilerOptions) -> Vec<String> {
    let library = parse_program(program, &FileId::default(), options).unwrap();
    let diagnostics = match analyze(&[&library], options) {
        Ok((_, context)) => context.diagnostics().to_vec(),
        Err(diagnostics) => diagnostics,
    };
    diagnostic_codes(&diagnostics)
        .into_iter()
        .map(String::from)
        .collect()
}

/// The codes analyzing a function block with `BIT` variables `a` and `b` and
/// `BOOL` variable `r` reports for `body`, under the TwinCAT dialect.
fn body_codes(body: &str) -> Vec<String> {
    let program = format!(
        "FUNCTION_BLOCK FB
VAR a : BIT; b : BIT; r : BOOL; END_VAR
{body}
END_FUNCTION_BLOCK"
    );
    analysis_codes(&program, &CompilerOptions::from_dialect(Dialect::TwinCat))
}

fn code(problem: Problem) -> String {
    problem.code().to_string()
}

#[spec_test(REQ_BIT_analyzer_002)]
#[test]
fn analyze_when_bit_type_off_and_program_names_type_bit_then_ok() {
    let program = "TYPE bit : BOOL; END_TYPE
TYPE Other : STRUCT a : INT; END_STRUCT; END_TYPE
FUNCTION_BLOCK FB
VAR m : bit; b : BOOL; END_VAR
m := TRUE;
b := m AND b;
END_FUNCTION_BLOCK";

    assert!(analysis_codes(program, &CompilerOptions::default()).is_empty());
}

#[spec_test(REQ_BIT_analyzer_003)]
#[test]
fn analyze_when_bit_assigned_to_bit_then_ok() {
    assert!(body_codes("a := b;").is_empty());
}

#[spec_test(REQ_BIT_analyzer_003)]
#[test]
fn analyze_when_bool_assigned_to_bit_then_p4035() {
    assert_eq!(
        body_codes("a := r;"),
        [code(Problem::AssignmentTypeMismatch)]
    );
}

#[spec_test(REQ_BIT_analyzer_003)]
#[test]
fn analyze_when_bit_assigned_to_bool_then_p4035() {
    assert_eq!(
        body_codes("r := a;"),
        [code(Problem::AssignmentTypeMismatch)]
    );
}

#[spec_test(REQ_BIT_analyzer_004)]
#[test]
fn analyze_when_boolean_literals_assigned_to_bit_then_ok() {
    assert!(body_codes("a := TRUE; b := FALSE;").is_empty());
}

#[spec_test(REQ_BIT_analyzer_005)]
#[test]
fn analyze_when_bits_compared_for_equality_then_ok() {
    assert!(body_codes("r := a = b;").is_empty());
}

#[spec_test(REQ_BIT_analyzer_005)]
#[test]
fn analyze_when_bit_is_if_condition_then_p4072() {
    assert_eq!(
        body_codes("IF a THEN r := TRUE; END_IF;"),
        [code(Problem::ConditionTypeInvalid)]
    );
}

#[spec_test(REQ_BIT_analyzer_005)]
#[test]
fn analyze_when_bit_and_bool_then_p4049() {
    assert!(body_codes("r := a AND r;").contains(&code(Problem::OperatorOperandTypeMismatch)));
}

#[spec_test(REQ_BIT_analyzer_006)]
#[test]
fn analyze_when_bit_passed_for_any_then_ok() {
    assert!(body_codes("a := SEL(r, a, b); b := MOVE(a);").is_empty());
}

#[spec_test(REQ_BIT_analyzer_006)]
#[test]
fn analyze_when_bit_passed_for_any_elementary_then_p4026() {
    assert_eq!(
        body_codes("a := MAX(a, b);"),
        vec![code(Problem::FunctionCallArgTypeMismatch); 2]
    );
}
