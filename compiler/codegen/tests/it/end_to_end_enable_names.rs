//! End-to-end tests of `EN` and `ENO`: a function block's own enable input
//! and output under each alternative of `--policy-en-eno`, and variables
//! named after them, which `--allow-keywords-as-names` allows anywhere
//! (they are keywords, IEC 61131-3:2003, annex C).

use ironplc_parser::options::{CompilerOptions, EnEno};

use crate::common::assert_run_with;

/// A block that declares `EN` and `ENO`, adds `inc` to `total`, and clears
/// `ENO` itself when `inc` is negative; a program calls it four times in one
/// scan and keeps what each call left.
const COUNT: &str = "
FUNCTION_BLOCK COUNT
  VAR_INPUT
    EN : BOOL := TRUE;
    inc : INT;
  END_VAR
  VAR_OUTPUT
    ENO : BOOL;
    total : INT;
  END_VAR
  total := total + inc;
  IF inc < 0 THEN
    ENO := FALSE;
  END_IF;
END_FUNCTION_BLOCK

PROGRAM main
  VAR
    c : COUNT;
    t1, t2, t3, t4 : INT;
    d1, d2, d3, d4 : BOOL;
  END_VAR
  c(EN := TRUE, inc := 5, ENO => d1);
  t1 := c.total;
  c(EN := FALSE, inc := 100, ENO => d2);
  t2 := c.total;
  c(EN := TRUE, inc := 100, ENO => d3);
  t3 := c.total;
  c(EN := TRUE, inc := -1, ENO => d4);
  t4 := c.total;
END_PROGRAM
";

/// Under `execution-control`, a call with `EN` `FALSE` runs nothing of the
/// body, leaves `total` as it was and reports `ENO` `FALSE`; a call with
/// `EN` `TRUE` runs it and reports `ENO` `TRUE`, unless the body clears it.
#[test]
fn end_to_end_when_execution_control_and_block_declares_en_and_eno_then_en_gates_body() {
    assert_run_with::<i32>(
        COUNT,
        &CompilerOptions::default(),
        &[
            ("t1", 5),
            ("d1", 1),
            ("t2", 5),
            ("d2", 0),
            ("t3", 105),
            ("d3", 1),
            ("t4", 104),
            ("d4", 0),
        ],
    );
}

/// Under `ordinary`, `EN` and `ENO` are variables like any other: every
/// call runs the body, and `ENO` is only what the body assigns it.
#[test]
fn end_to_end_when_ordinary_and_block_declares_en_and_eno_then_body_always_runs() {
    assert_run_with::<i32>(
        COUNT,
        &CompilerOptions {
            policy_en_eno: EnEno::Ordinary,
            ..CompilerOptions::default()
        },
        &[
            ("t1", 5),
            ("d1", 0),
            ("t2", 105),
            ("d2", 0),
            ("t3", 205),
            ("d3", 0),
            ("t4", 204),
            ("d4", 0),
        ],
    );
}

e2e_i32_with!(
    end_to_end_when_keywords_as_names_and_program_variables_named_en_and_eno_then_read_and_written,
    CompilerOptions {
        allow_keywords_as_names: true,
        ..CompilerOptions::default()
    },
    "
PROGRAM main
  VAR
    en : BOOL := FALSE;
    ENO : BOOL;
  END_VAR
  ENO := NOT en;
END_PROGRAM
",
    &[("en", 0), ("ENO", 1)],
);
