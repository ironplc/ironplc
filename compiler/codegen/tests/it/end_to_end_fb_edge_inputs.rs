//! End-to-end tests of function block and program inputs declared `R_EDGE`
//! or `F_EDGE` (`specs/design/lowered-program.md`, "Edge inputs"): the body
//! reads the `Q` of a trigger the instance holds, called once on each call
//! with the value the input holds for that call.

use ironplc_parser::options::{CompilerOptions, FTrigFirstCall};
use rstest::rstest;

use crate::common::run_scans;
use crate::compile_body::options;

/// A block with a rising edge input `r` and a falling edge input `f`, whose
/// outputs give what the body reads of each.
const EDGES: &str = "
    FUNCTION_BLOCK EDGES
      VAR_INPUT
        r : BOOL R_EDGE;
        f : BOOL F_EDGE;
      END_VAR
      VAR_OUTPUT qr : BOOL; qf : BOOL; END_VAR
      qr := r;
      qf := f;
    END_FUNCTION_BLOCK";

/// `EDGES` and a program that calls one instance of it each scan with `x`
/// for both inputs.
fn one_instance() -> String {
    format!(
        "{EDGES}
        PROGRAM main
          VAR e : EDGES; x : BOOL; qr : BOOL; qf : BOOL; END_VAR
          e(r := x, f := x, qr => qr, qf => qf);
        END_PROGRAM"
    )
}

/// Runs `source` one scan for each value of `inputs`, written to `x` before
/// the scan, and gives what `outputs` read after each scan.
fn trace<const N: usize>(
    source: &str,
    options: &CompilerOptions,
    inputs: &[i32],
    outputs: [&str; N],
) -> Vec<[i32; N]> {
    let mut observed = Vec::new();
    run_scans(source, options, |session| {
        for (scan, x) in inputs.iter().enumerate() {
            session.write("x", *x);
            session.scan(scan as u64 * 1_000).unwrap();
            observed.push(outputs.map(|name| session.read_as::<i32>(name)));
        }
    });
    observed
}

/// REQ-LOW-lowering-223, REQ-LOW-lowering-224: the body reads a rising edge
/// input `TRUE` on the call its value goes from `FALSE` to `TRUE`, and only
/// on that call.
#[test]
fn run_when_rising_edge_input_rises_then_body_reads_true_once() {
    let observed = trace(&one_instance(), &options(), &[0, 1, 1, 0, 1, 0], ["qr"]);
    assert_eq!(observed, [[0], [1], [0], [0], [1], [0]]);
}

/// REQ-LOW-lowering-223, REQ-LOW-lowering-224: the body reads a falling edge
/// input `TRUE` on the call its value goes from `TRUE` to `FALSE`, and only
/// on that call.
#[test]
fn run_when_falling_edge_input_falls_then_body_reads_true_once() {
    let observed = trace(&one_instance(), &options(), &[1, 0, 0, 1, 0, 1], ["qf"]);
    assert_eq!(observed, [[0], [1], [0], [0], [1], [0]]);
}

/// REQ-LOW-lowering-222: an input held `TRUE` over several calls is a rising
/// edge on the first of them only, as the trigger's state lasts from one call
/// to the next.
#[test]
fn run_when_rising_edge_input_held_true_then_edge_on_first_call_only() {
    let observed = trace(&one_instance(), &options(), &[1, 1, 1, 1], ["qr", "qf"]);
    assert_eq!(observed, [[1, 0], [0, 0], [0, 0], [0, 0]]);
}

/// REQ-LOW-lowering-223: the trigger runs on each call of the body, not once
/// a scan, so of two calls in one scan with the input `TRUE`, only the first
/// reads the edge.
#[test]
fn run_when_instance_called_twice_in_scan_then_edge_on_first_call_only() {
    let source = format!(
        "{EDGES}
        PROGRAM main
          VAR e : EDGES; x : BOOL; first : BOOL; second : BOOL; END_VAR
          e(r := x, qr => first);
          e(r := x, qr => second);
        END_PROGRAM"
    );
    let observed = trace(&source, &options(), &[0, 1, 1, 0, 1], ["first", "second"]);
    assert_eq!(observed, [[0, 0], [1, 0], [0, 0], [0, 0], [1, 0]]);
}

/// REQ-LOW-lowering-222: each instance has a trigger of its own, so an edge
/// one instance sees leaves the other's state as it was.
#[test]
fn run_when_two_instances_then_each_detects_its_own_edges() {
    let source = format!(
        "{EDGES}
        PROGRAM main
          VAR a : EDGES; b : EDGES; x : BOOL; y : BOOL; qa : BOOL; qb : BOOL; END_VAR
          a(r := x, qr => qa);
          b(r := y, qr => qb);
        END_PROGRAM"
    );
    run_scans(&source, &options(), |session| {
        let observed = [(1, 0), (1, 1), (0, 1), (1, 0), (1, 1)].map(|(x, y)| {
            session.write("x", x);
            session.write("y", y);
            session.scan(0).unwrap();
            (session.read_as::<i32>("qa"), session.read_as::<i32>("qb"))
        });
        assert_eq!(observed, [(1, 0), (0, 1), (0, 0), (1, 0), (0, 1)]);
    });
}

/// REQ-LOW-lowering-224: the input itself holds the value the caller passed,
/// so the caller reads that value back, not the edge the body reads.
#[test]
fn run_when_caller_reads_edge_input_then_reads_value_passed() {
    let source = format!(
        "{EDGES}
        PROGRAM main
          VAR e : EDGES; x : BOOL; raw : BOOL; edge : BOOL; END_VAR
          e(r := x, qr => edge);
          raw := e.r;
        END_PROGRAM"
    );
    let observed = trace(&source, &options(), &[1, 1, 0], ["raw", "edge"]);
    assert_eq!(observed, [[1, 1], [1, 0], [0, 0]]);
}

/// REQ-LOW-lowering-224: a call that omits an edge input leaves the input,
/// and so the trigger's `CLK`, the value it held before, which is no edge.
#[test]
fn run_when_call_omits_edge_input_then_no_new_edge() {
    let source = format!(
        "{EDGES}
        PROGRAM main
          VAR e : EDGES; x : BOOL; first : BOOL; second : BOOL; END_VAR
          e(r := x, qr => first);
          e(qr => second);
        END_PROGRAM"
    );
    let observed = trace(&source, &options(), &[1, 1, 0, 1], ["first", "second"]);
    assert_eq!(observed, [[1, 0], [0, 0], [0, 0], [1, 0]]);
}

/// REQ-LOW-lowering-223: the falling edge input's trigger is `F_TRIG`
/// itself, so whether a first call with the input `FALSE` is an edge is
/// what `--policy-f-trig-first-call` selects, as it is for `F_TRIG`.
#[rstest]
#[case::edge(FTrigFirstCall::Edge, [[1], [0], [0], [1]])]
#[case::no_edge(FTrigFirstCall::NoEdge, [[0], [0], [0], [1]])]
fn run_when_falling_edge_input_first_call_false_then_as_policy_says(
    #[case] first_call: FTrigFirstCall,
    #[case] expected: [[i32; 1]; 4],
) {
    let options = CompilerOptions {
        policy_f_trig_first_call: first_call,
        ..options()
    };
    let observed = trace(&one_instance(), &options, &[0, 0, 1, 0], ["qf"]);
    assert_eq!(observed, expected);
}

/// REQ-LOW-lowering-224: a body reads an edge input as many times as it
/// likes, each read the same edge, and reads the edge in conditions as in
/// assignments.
#[test]
fn run_when_body_reads_edge_input_in_condition_then_counts_edges() {
    let source = "
        FUNCTION_BLOCK COUNTER
          VAR_INPUT pulse : BOOL R_EDGE; END_VAR
          VAR_OUTPUT count : DINT; seen : BOOL; END_VAR
          IF pulse THEN
            count := count + 1;
          END_IF;
          seen := pulse AND pulse;
        END_FUNCTION_BLOCK
        PROGRAM main
          VAR c : COUNTER; x : BOOL; count : DINT; seen : BOOL; END_VAR
          c(pulse := x, count => count, seen => seen);
        END_PROGRAM";
    let observed = trace(
        source,
        &options(),
        &[1, 1, 0, 1, 0, 0, 1],
        ["count", "seen"],
    );
    assert_eq!(
        observed,
        [[1, 1], [1, 0], [1, 0], [2, 1], [2, 0], [2, 0], [3, 1]]
    );
}

/// REQ-LOW-codegen-225: a block with an edge input that another block holds
/// keeps its trigger in its own fields, which the outer block's instance
/// holds.
#[test]
fn run_when_block_with_edge_input_held_by_block_then_detects_edges() {
    let source = format!(
        "{EDGES}
        FUNCTION_BLOCK OUTER
          VAR_INPUT v : BOOL; END_VAR
          VAR_OUTPUT q : BOOL; END_VAR
          VAR inner : EDGES; END_VAR
          inner(r := v);
          q := inner.qr;
        END_FUNCTION_BLOCK
        PROGRAM main
          VAR o : OUTER; x : BOOL; q : BOOL; END_VAR
          o(v := x, q => q);
        END_PROGRAM"
    );
    let observed = trace(&source, &options(), &[0, 1, 1, 0, 1], ["q"]);
    assert_eq!(observed, [[0], [1], [0], [0], [1]]);
}

/// REQ-LOW-lowering-222: a program's input may be an edge input too, whose
/// trigger the program instance holds.
#[test]
fn run_when_program_input_is_edge_input_then_body_reads_edge() {
    let source = "
        PROGRAM main
          VAR_INPUT x : BOOL R_EDGE; END_VAR
          VAR_OUTPUT q : BOOL; END_VAR
          q := x;
        END_PROGRAM";
    let observed = trace(source, &options(), &[1, 1, 0, 1, 1], ["q"]);
    assert_eq!(observed, [[1], [0], [0], [1], [0]]);
}

/// REQ-LOW-lowering-222: an edge input of a derived type of `BOOL` detects
/// edges as a `BOOL` one does.
#[test]
fn run_when_edge_input_of_derived_bool_then_body_reads_edge() {
    let source = "
        TYPE Flag : BOOL; END_TYPE
        FUNCTION_BLOCK DETECT
          VAR_INPUT r : Flag R_EDGE; END_VAR
          VAR_OUTPUT q : BOOL; END_VAR
          q := r;
        END_FUNCTION_BLOCK
        PROGRAM main
          VAR d : DETECT; x : BOOL; q : BOOL; END_VAR
          d(r := x, q => q);
        END_PROGRAM";
    let observed = trace(source, &options(), &[0, 1, 1, 0, 1], ["q"]);
    assert_eq!(observed, [[0], [1], [0], [0], [1]]);
}

/// A block with a rising edge input `r`, which its body reads, and a block
/// that extends it, whose body reads the input it inherits.
const INHERITED: &str = "
    FUNCTION_BLOCK BASE
      VAR_INPUT r : BOOL R_EDGE; END_VAR
      VAR_OUTPUT q : BOOL; END_VAR
      q := r;
    END_FUNCTION_BLOCK
    FUNCTION_BLOCK DERIVED EXTENDS BASE
      VAR_OUTPUT d : BOOL; END_VAR
      d := r;
    END_FUNCTION_BLOCK";

/// REQ-LOW-lowering-225: the body of a block that extends another reads an
/// edge input it inherits `TRUE` on the call its value rises, and only then.
#[test]
fn run_when_derived_block_reads_inherited_edge_input_then_body_reads_edge() {
    let source = format!(
        "{INHERITED}
        PROGRAM main
          VAR b : DERIVED; x : BOOL; d : BOOL; END_VAR
          b(r := x, d => d);
        END_PROGRAM"
    );
    let observed = trace(&source, &options(), &[0, 1, 1, 0, 1], ["d"]);
    assert_eq!(observed, [[0], [1], [0], [0], [1]]);
}

/// REQ-LOW-lowering-225: an instance of the base and one of the block that
/// extends it each detect the edges of their own input; the base's body
/// still runs its trigger when an instance of the base is called.
#[test]
fn run_when_base_and_derived_instances_then_each_detects_its_own_edges() {
    let source = format!(
        "{INHERITED}
        PROGRAM main
          VAR b : BASE; e : DERIVED; x : BOOL; q : BOOL; d : BOOL; END_VAR
          b(r := x, q => q);
          e(r := NOT x, d => d);
        END_PROGRAM"
    );
    let observed = trace(&source, &options(), &[0, 0, 1, 1, 0], ["q", "d"]);
    assert_eq!(observed, [[0, 1], [0, 0], [1, 0], [0, 0], [0, 1]]);
}

/// REQ-LOW-lowering-225: a block two levels down an `EXTENDS` chain detects
/// the edges of an input its root declares and of one of its own, once on
/// each call.
#[test]
fn run_when_inherited_and_own_edge_inputs_then_body_reads_each_edge() {
    let source = format!(
        "{INHERITED}
        FUNCTION_BLOCK LEAF EXTENDS DERIVED
          VAR_INPUT f : BOOL F_EDGE; END_VAR
          VAR_OUTPUT rises : INT; falls : INT; END_VAR
          IF r THEN rises := rises + 1; END_IF;
          IF f THEN falls := falls + 1; END_IF;
        END_FUNCTION_BLOCK
        PROGRAM main
          VAR l : LEAF; x : BOOL; rises : INT; falls : INT; END_VAR
          l(r := x, f := x, rises => rises, falls => falls);
        END_PROGRAM"
    );
    let observed = trace(&source, &options(), &[1, 1, 0, 1, 0, 0], ["rises", "falls"]);
    assert_eq!(observed, [[1, 0], [1, 0], [1, 1], [2, 1], [2, 2], [2, 2]]);
}
