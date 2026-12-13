//! End-to-end tests of a function block whose body, or one of its methods,
//! calls an instance that a field of the block holds, and reads and writes
//! that instance's fields (REQ-LOW-codegen-221): a standard block's and a
//! user-defined block's, over several scans, each instance of the outer
//! block with the held instance of its own.

use crate::common::{run_scans, Duration};
use crate::compile_body::options;

/// REQ-LOW-codegen-221: a timer a block holds keeps its state from one call
/// of the block to the next, and the block reads each round's outputs.
#[test]
fn run_when_block_calls_timer_it_holds_then_outputs_follow_time() {
    let source = "
        FUNCTION_BLOCK DELAY
          VAR t : TON; END_VAR
          VAR_OUTPUT q : BOOL; et : TIME; END_VAR
          t(IN := TRUE, PT := T#5S);
          q := t.Q;
          et := t.ET;
        END_FUNCTION_BLOCK
        PROGRAM main
          VAR d : DELAY; done : BOOL; elapsed : TIME; END_VAR
          d();
          done := d.q;
          elapsed := d.et;
        END_PROGRAM";
    run_scans(source, &options(), |session| {
        let observed = [0, 2, 4, 6].map(|seconds| {
            session.scan(seconds * 1_000_000).unwrap();
            (
                session.read_as::<i32>("done"),
                session.read_as::<Duration>("elapsed"),
            )
        });
        assert_eq!(
            observed,
            [
                (0, Duration::ZERO),
                (0, Duration::seconds(2)),
                (0, Duration::seconds(4)),
                (1, Duration::seconds(5)),
            ]
        );
    });
}

/// REQ-LOW-codegen-221: each instance of a block calls the trigger it holds
/// itself, so an edge one instance sees leaves the other's trigger as it
/// was.
#[test]
fn run_when_two_instances_call_trigger_they_hold_then_each_keeps_its_own() {
    let source = "
        FUNCTION_BLOCK DETECT
          VAR_INPUT clk : BOOL; END_VAR
          VAR_OUTPUT q : BOOL; END_VAR
          VAR t : R_TRIG; END_VAR
          t(CLK := clk);
          q := t.Q;
        END_FUNCTION_BLOCK
        PROGRAM main
          VAR a : DETECT; b : DETECT; x : BOOL; y : BOOL; qa : BOOL; qb : BOOL; END_VAR
          a(clk := x, q => qa);
          b(clk := y, q => qb);
        END_PROGRAM";
    run_scans(source, &options(), |session| {
        let observed = [(1, 0), (1, 1), (0, 1), (1, 0)].map(|(x, y)| {
            session.write("x", x);
            session.write("y", y);
            session.scan(0).unwrap();
            (session.read_as::<i32>("qa"), session.read_as::<i32>("qb"))
        });
        assert_eq!(observed, [(1, 0), (0, 1), (0, 0), (1, 0)]);
    });
}

/// A user-defined block that the outer block holds, and its method.
const INNER: &str = "
    FUNCTION_BLOCK INNER
      VAR_INPUT v : DINT; END_VAR
      VAR_OUTPUT q : DINT; calls : DINT; END_VAR
      METHOD Twice : DINT
        Twice := q * 2;
      END_METHOD
      q := v;
      calls := calls + 1;
    END_FUNCTION_BLOCK";

/// REQ-LOW-codegen-221: a block calls a user-defined block it holds with an
/// input and an output, stores in one of its fields outside a call, and
/// calls one of its methods; the held instance counts its calls from one
/// call of the outer block to the next.
#[test]
fn run_when_block_calls_user_block_it_holds_then_inputs_outputs_and_methods() {
    let source = format!(
        "{INNER}
         FUNCTION_BLOCK OUTER
           VAR_INPUT d : DINT; END_VAR
           VAR_OUTPUT r : DINT; r2 : DINT; twice : DINT; calls : DINT; END_VAR
           VAR inner : INNER; END_VAR
           inner(v := d, q => r);
           inner.v := d + 1;
           inner();
           r2 := inner.q;
           twice := inner.Twice();
           calls := inner.calls;
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR o : OUTER; r : DINT; r2 : DINT; twice : DINT; calls : DINT; END_VAR
           o(d := 5, r => r, r2 => r2, twice => twice, calls => calls);
         END_PROGRAM"
    );
    run_scans(&source, &options(), |session| {
        session.scan(0).unwrap();
        assert_eq!(session.read_as::<i32>("r"), 5);
        assert_eq!(session.read_as::<i32>("r2"), 6);
        assert_eq!(session.read_as::<i32>("twice"), 12);
        assert_eq!(session.read_as::<i32>("calls"), 2);
        session.scan(1).unwrap();
        assert_eq!(session.read_as::<i32>("calls"), 4);
    });
}

/// REQ-LOW-codegen-221: a method of a block calls an instance the block
/// holds, the same instance its body calls.
#[test]
fn run_when_method_calls_instance_block_holds_then_body_sees_its_state() {
    let source = format!(
        "{INNER}
         FUNCTION_BLOCK OUTER
           VAR_OUTPUT calls : DINT; END_VAR
           VAR inner : INNER; END_VAR
           METHOD Bump : DINT
             inner(v := 3);
             Bump := inner.q;
           END_METHOD
           inner();
           calls := inner.calls;
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR o : OUTER; bumped : DINT; calls : DINT; END_VAR
           bumped := o.Bump();
           o(calls => calls);
         END_PROGRAM"
    );
    run_scans(&source, &options(), |session| {
        session.scan(0).unwrap();
        assert_eq!(session.read_as::<i32>("bumped"), 3);
        assert_eq!(session.read_as::<i32>("calls"), 2);
    });
}
