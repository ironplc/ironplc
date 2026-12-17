//! End-to-end tests for a CASE whose ELSE body has no statement
//! (`--allow-missing-semicolon`).

use crate::common::Value;
use ironplc_parser::options::CompilerOptions;

// No label matches, so the empty ELSE is taken: it runs nothing and leaves
// `n` as it was. A matching label still runs its branch.
e2e_with!(
    end_to_end_when_empty_case_else_taken_then_runs_nothing,
    CompilerOptions {
        allow_missing_semicolon: true,
        ..CompilerOptions::default()
    },
    "PROGRAM main
VAR
    c : INT := 5;
    n : INT := 7;
    d : INT := 1;
    m : INT := 7;
END_VAR
CASE c OF
    1: n := 1;
ELSE
    (* None *)
END_CASE
CASE d OF
    1: m := 1;
ELSE
END_CASE
END_PROGRAM",
    &[("n", Value::from(7)), ("m", Value::from(1))],
);
