//! End-to-end tests of function blocks that call other function blocks, nested
//! deep enough that the operand stack the container reserves must cover every
//! body on the path at once (REQ-LOW-codegen-228): a block nested in a block,
//! three blocks deep, a block reached through a method, and an instance a
//! block holds called through one of its methods.

use crate::common::run_scans;
use crate::compile_body::options;

/// A block whose body is deeper than the bodies that call it.
const INNER: &str = "
    FUNCTION_BLOCK INNER
      VAR_INPUT x : LREAL; END_VAR
      VAR_OUTPUT y : LREAL; END_VAR
      y := x * 2.0 + (x * 3.0 + (x * 4.0 + x * 5.0));
    END_FUNCTION_BLOCK";

/// REQ-LOW-codegen-228: the program of issue 2863, a block that calls a block
/// it holds, runs.
#[test]
fn run_when_block_calls_block_it_holds_then_runs() {
    let source = "
        FUNCTION_BLOCK INNER
          VAR_INPUT x : LREAL; END_VAR
          VAR_OUTPUT y : LREAL; END_VAR
          y := x * 2.0;
        END_FUNCTION_BLOCK
        FUNCTION_BLOCK OUTER
          VAR i : INNER; END_VAR
          i();
        END_FUNCTION_BLOCK
        PROGRAM main
          VAR o : OUTER; END_VAR
          o();
        END_PROGRAM";
    run_scans(source, &options(), |session| {
        session.scan(0).unwrap();
        session.scan(1).unwrap();
    });
}

/// REQ-LOW-codegen-228: blocks nested three deep each run, and the innermost
/// result reaches the program.
#[test]
fn run_when_blocks_nested_three_deep_then_innermost_result_reaches_program() {
    let source = format!(
        "{INNER}
         FUNCTION_BLOCK MIDDLE
           VAR_INPUT x : LREAL; END_VAR
           VAR_OUTPUT y : LREAL; END_VAR
           VAR i : INNER; END_VAR
           i(x := x, y => y);
         END_FUNCTION_BLOCK
         FUNCTION_BLOCK OUTER
           VAR_INPUT x : LREAL; END_VAR
           VAR_OUTPUT y : LREAL; END_VAR
           VAR m : MIDDLE; END_VAR
           m(x := x, y => y);
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR o : OUTER; y : LREAL; END_VAR
           o(x := 1.0, y => y);
         END_PROGRAM"
    );
    run_scans(&source, &options(), |session| {
        session.scan(0).unwrap();
        assert_eq!(session.read_as::<f64>("y"), 14.0);
    });
}

/// REQ-LOW-codegen-228: a block that calls a method of a block it holds, which
/// calls a block that one holds, runs, and the result reaches the program.
#[test]
fn run_when_block_calls_method_that_calls_block_then_result_reaches_program() {
    let source = format!(
        "{INNER}
         FUNCTION_BLOCK MIDDLE
           VAR i : INNER; END_VAR
           METHOD Compute : LREAL
             VAR_INPUT x : LREAL; END_VAR
             i(x := x);
             Compute := i.y;
           END_METHOD
         END_FUNCTION_BLOCK
         FUNCTION_BLOCK OUTER
           VAR_OUTPUT y : LREAL; END_VAR
           VAR m : MIDDLE; END_VAR
           y := m.Compute(2.0);
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR o : OUTER; y : LREAL; END_VAR
           o(y => y);
         END_PROGRAM"
    );
    run_scans(&source, &options(), |session| {
        session.scan(0).unwrap();
        assert_eq!(session.read_as::<f64>("y"), 28.0);
    });
}

/// REQ-LOW-codegen-228: a program that calls a method of a block, which calls
/// an instance the block holds, which calls blocks nested two deep in turn,
/// runs, and the result reaches the program.
#[test]
fn run_when_method_calls_instance_block_holds_then_result_reaches_program() {
    let source = format!(
        "{INNER}
         FUNCTION_BLOCK MIDDLE
           VAR_INPUT x : LREAL; END_VAR
           VAR_OUTPUT y : LREAL; END_VAR
           VAR i : INNER; END_VAR
           i(x := x, y => y);
         END_FUNCTION_BLOCK
         FUNCTION_BLOCK UPPER
           VAR_INPUT x : LREAL; END_VAR
           VAR_OUTPUT y : LREAL; END_VAR
           VAR m : MIDDLE; END_VAR
           m(x := x, y => y);
         END_FUNCTION_BLOCK
         FUNCTION_BLOCK OUTER
           VAR m : UPPER; END_VAR
           METHOD Compute : LREAL
             m(x := 3.0);
             Compute := m.y;
           END_METHOD
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR o : OUTER; y : LREAL; END_VAR
           y := o.Compute();
         END_PROGRAM"
    );
    run_scans(&source, &options(), |session| {
        session.scan(0).unwrap();
        assert_eq!(session.read_as::<f64>("y"), 42.0);
    });
}
