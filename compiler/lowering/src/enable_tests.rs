//! Tests of lowering a function block's own `EN` and `ENO`
//! (`specs/design/lowered-program.md`, "A function block's own EN and
//! ENO"): the statements that begin its body under each alternative of
//! `--policy-en-eno`.

use ironplc_container::policy::EnEno;
use ironplc_ir::lowered::Stmt;
use ironplc_parser::options::CompilerOptions;

use crate::test_support::{lower_whole_with, options, pou};
use crate::PartialProgram;

/// One task running the instance `inst` of the program `main`.
const CONFIGURATION: &str = "
CONFIGURATION config
  RESOURCE res ON PLC
    TASK t(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM inst WITH t : main;
  END_RESOURCE
END_CONFIGURATION
";

/// `block`, which declares the function block `Count`, and a program that
/// calls it once, under the alternative `policy` of `--policy-en-eno`.
fn whole(block: &str, policy: EnEno) -> PartialProgram {
    let options = CompilerOptions {
        policy_en_eno: policy,
        ..options()
    };
    let main = "
PROGRAM main
  VAR c : Count; END_VAR
  c();
END_PROGRAM
";
    lower_whole_with(&format!("{block}{main}{CONFIGURATION}"), &options)
}

/// The text of what each top-level statement of the body of `Count`
/// lowered to, one statement a line.
fn statements(program: &PartialProgram) -> Vec<Vec<String>> {
    let count = pou(program, "Count");
    (0..)
        .map_while(|index| program.statement(count, index))
        .map(|lowered| {
            lowered
                .expect("the statement lowers")
                .iter()
                .map(Stmt::to_string)
                .collect()
        })
        .collect()
}

/// A block that declares `EN` and `ENO` and counts.
const EN_AND_ENO: &str = "
FUNCTION_BLOCK Count
  VAR_INPUT EN : BOOL := TRUE; END_VAR
  VAR_OUTPUT ENO : BOOL; total : INT; END_VAR
  total := total + 1;
END_FUNCTION_BLOCK
";

/// REQ-LOW-lowering-234, REQ-LOW-lowering-235: the body begins with the
/// `If` on `EN` that sets `ENO` to `FALSE` and returns, then sets `ENO` to
/// `TRUE`, before its own statements.
#[test]
fn statements_when_execution_control_and_en_and_eno_then_check_then_set_then_body() {
    let program = whole(EN_AND_ENO, EnEno::ExecutionControl);

    assert_eq!(
        statements(&program),
        [
            vec!["if (read bool v0^.f0)\nelse\n  assign v0^.f1 (const bool false)\n  return\nend"],
            vec!["assign v0^.f1 (const bool true)"],
            vec!["assign v0^.f2 (truncate 16 (add i32s (read i32s v0^.f2) (const i32s 1)))"],
        ]
    );
}

/// REQ-LOW-lowering-234: a block that declares `EN` but no `ENO` returns
/// when `EN` is `FALSE` and assigns nothing.
#[test]
fn statements_when_execution_control_and_only_en_then_check_returns() {
    let program = whole(
        "
FUNCTION_BLOCK Count
  VAR_INPUT EN : BOOL := TRUE; END_VAR
  VAR_OUTPUT done : BOOL; total : INT; END_VAR
  total := total + 1;
END_FUNCTION_BLOCK
",
        EnEno::ExecutionControl,
    );

    assert_eq!(
        statements(&program)[0],
        ["if (read bool v0^.f0)\nelse\n  return\nend"]
    );
}

/// REQ-LOW-lowering-235: a block that declares `ENO` but no `EN` sets it to
/// `TRUE` before its own statements.
#[test]
fn statements_when_execution_control_and_only_eno_then_set_true_first() {
    let program = whole(
        "
FUNCTION_BLOCK Count
  VAR_INPUT run : BOOL; END_VAR
  VAR_OUTPUT ENO : BOOL; total : INT; END_VAR
  total := total + 1;
END_FUNCTION_BLOCK
",
        EnEno::ExecutionControl,
    );

    assert_eq!(statements(&program)[0], ["assign v0^.f1 (const bool true)"]);
}

/// REQ-LOW-lowering-236: under `ordinary` the body begins with its own
/// statements.
#[test]
fn statements_when_ordinary_then_body_only() {
    let program = whole(EN_AND_ENO, EnEno::Ordinary);

    assert_eq!(
        statements(&program),
        [vec![
            "assign v0^.f2 (truncate 16 (add i32s (read i32s v0^.f2) (const i32s 1)))"
        ]]
    );
}

/// REQ-LOW-lowering-235: the enable statements come before the trigger of
/// an edge input, which a call that `EN` skips does not run.
#[test]
fn statements_when_execution_control_and_edge_input_then_enable_before_trigger() {
    let program = whole(
        "
FUNCTION_BLOCK Count
  VAR_INPUT EN : BOOL := TRUE; pulse : BOOL R_EDGE; END_VAR
  VAR_OUTPUT ENO : BOOL; total : INT; END_VAR
  IF pulse THEN total := total + 1; END_IF;
END_FUNCTION_BLOCK
",
        EnEno::ExecutionControl,
    );
    let lowered = statements(&program);

    assert!(lowered[0][0].starts_with("if (read bool v0^.f0)"));
    assert_eq!(lowered[1], ["assign v0^.f2 (const bool true)"]);
    assert!(lowered[2][1].starts_with("fb-call"), "{:?}", lowered[2]);
}

/// A block that inherits `EN` through `EXTENDS` is not lowered yet: its
/// body would have to give the base's declaration its meaning.
#[test]
fn lower_program_when_execution_control_and_inherited_en_then_unsupported_at_block() {
    let options = CompilerOptions {
        policy_en_eno: EnEno::ExecutionControl,
        ..options()
    };
    let source = format!(
        "
FUNCTION_BLOCK Base
  VAR_INPUT EN : BOOL := TRUE; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK Count EXTENDS Base
  VAR_OUTPUT total : INT; END_VAR
  total := total + 1;
END_FUNCTION_BLOCK
PROGRAM main
  VAR c : Count; END_VAR
  c();
END_PROGRAM
{CONFIGURATION}"
    );

    let diagnostics = lower_whole_with(&source, &options)
        .into_program()
        .expect_err("the program does not lower whole");

    let reported: Vec<(&str, &str)> = diagnostics
        .iter()
        .map(|diagnostic| {
            let location = &diagnostic.primary.location;
            (
                diagnostic.code.as_str(),
                &source[location.start..location.end],
            )
        })
        .collect();
    assert_eq!(reported, [("P9999", "Count")]);
}
