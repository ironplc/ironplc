//! Tests of lowering calls of function blocks (REQ-LOW-lowering-069).

use crate::test_support::{lower, lower_bodies};

/// A block with two inputs and outputs of several types.
const BLOCK: &str = "
FUNCTION_BLOCK FB
VAR_INPUT x : DINT; s : SINT; END_VAR
VAR_OUTPUT q : DINT; done : BOOL; r : REAL; END_VAR
  q := x + s;
  done := q > 0;
  r := 1.5;
END_FUNCTION_BLOCK";

/// REQ-LOW-lowering-069: the inputs are assigned to the instance's fields in
/// the order the block declares them, whatever order the call names them
/// in, then the block runs, then each output is assigned from its field: a
/// negated output through `NOT`, and one stored in a wider type through the
/// conversion the analyzer recorded.
#[test]
fn lower_statement_when_block_called_then_inputs_call_and_outputs() {
    let outcome = lower(
        &format!(
            "{BLOCK}
             PROGRAM main VAR f : FB; a : DINT; b : BOOL; l : LREAL; END_VAR
               f(s := 3, x := a, q => a, NOT done => b, r => l);
             END_PROGRAM"
        ),
        "main",
    );
    assert_eq!(
        outcome.statements,
        [[
            "assign v0^.f0.f0 (read i32s v0^.f1)",
            "assign v0^.f0.f1 (const i32s 3)",
            "fb-call v0^.f0 pou1",
            "assign v0^.f1 (read i32s v0^.f0.f2)",
            "assign v0^.f2 (bool_not bool (read bool v0^.f0.f3))",
            "assign v0^.f3 (convert f64 (read f32 v0^.f0.f4))",
        ]
        .join("\n")]
    );
}

/// REQ-LOW-lowering-069: an input the call omits is not assigned, so it
/// keeps its value, and a call with no outputs ends with the call.
#[test]
fn lower_statement_when_input_omitted_then_not_assigned() {
    let outcome = lower(
        &format!(
            "{BLOCK}
             PROGRAM main VAR f : FB; END_VAR
               f(x := 1);
               f();
             END_PROGRAM"
        ),
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f0.f0 (const i32s 1)\nfb-call v0^.f0 pou1",
            "fb-call v0^.f0 pou1",
        ]
    );
}

/// A call inside another statement is among that statement's statements.
#[test]
fn lower_statement_when_block_called_inside_if_then_among_its_statements() {
    let outcome = lower(
        &format!(
            "{BLOCK}
             PROGRAM main VAR f : FB; enabled : BOOL; n : DINT; END_VAR
               IF enabled THEN
                 f(x := n, q => n);
               END_IF;
             END_PROGRAM"
        ),
        "main",
    );
    assert_eq!(
        outcome.statements,
        [[
            "if (read bool v0^.f1)",
            "  assign v0^.f0.f0 (read i32s v0^.f2)",
            "  fb-call v0^.f0 pou1",
            "  assign v0^.f2 (read i32s v0^.f0.f2)",
            "end",
        ]
        .join("\n")]
    );
}

/// REQ-LOW-lowering-232: a call that binds a `VAR_IN_OUT` assigns the field
/// a reference to the variable it names, before the call.
#[test]
fn lower_statement_when_in_out_bound_then_field_assigned_reference() {
    let outcome = lower(
        "FUNCTION_BLOCK Acc
         VAR_IN_OUT total : DINT; END_VAR
           total := total + 1;
         END_FUNCTION_BLOCK
         PROGRAM main VAR c : Acc; n : DINT; END_VAR
           c(total := n);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        ["assign v0^.f0.f0 (ref_to v0^.f1)\nfb-call v0^.f0 pou1"]
    );
}

/// REQ-LOW-lowering-069: a call of a standard timer lowers as a call of any
/// other block: its inputs stored in the instance's fields, the call of the
/// POU named after the block, then its outputs read from the fields.
#[test]
fn lower_statement_when_timer_called_then_inputs_call_and_outputs() {
    let outcome = lower(
        "PROGRAM main VAR t : TON; run : BOOL; done : BOOL; elapsed : TIME; END_VAR
           t(IN := run, PT := T#5S, Q => done, ET => elapsed);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [[
            "assign v0^.f0.f0 (read bool v0^.f1)",
            "assign v0^.f0.f1 (const i32s 5000)",
            "fb-call v0^.f0 pou1",
            "assign v0^.f2 (read bool v0^.f0.f2)",
            "assign v0^.f3 (read i32s v0^.f0.f3)",
        ]
        .join("\n")]
    );
}

/// REQ-LOW-lowering-069: a call of a standard counter stores each input it
/// supplies, an input stored narrower than it is computed narrowed as any
/// store is (REQ-LOW-lowering-046), and leaves an omitted input as it was.
#[test]
fn lower_statement_when_counter_called_then_inputs_call_and_outputs() {
    let outcome = lower(
        "PROGRAM main
           VAR c : CTU; d : CTD_LINT; a : INT; b : INT; q : BOOL; n : INT; m : LINT; END_VAR
           c(CU := q, PV := a + b, Q => q, CV => n);
           d(CD := TRUE, PV := m, CV => m);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            [
                "assign v0^.f0.f0 (read bool v0^.f4)",
                "assign v0^.f0.f2 (truncate 16 (add i32s (read i32s v0^.f2) (read i32s v0^.f3)))",
                "fb-call v0^.f0 pou1",
                "assign v0^.f4 (read bool v0^.f0.f3)",
                "assign v0^.f5 (read i32s v0^.f0.f4)",
            ]
            .join("\n"),
            [
                "assign v0^.f1.f0 (const bool true)",
                "assign v0^.f1.f2 (read i64s v0^.f6)",
                "fb-call v0^.f1 pou2",
                "assign v0^.f6 (read i64s v0^.f1.f4)",
            ]
            .join("\n"),
        ]
    );
}

/// A call in a block's body of an instance that is a field of the block
/// runs the field, reached through the body's instance parameter.
#[test]
fn lower_statement_when_block_instance_is_field_of_block_then_field_called() {
    let outcome = lower(
        &format!(
            "{BLOCK}
             FUNCTION_BLOCK Outer
             VAR inner : FB; n : DINT; END_VAR
               inner(x := n);
             END_FUNCTION_BLOCK
             PROGRAM main VAR o : Outer; END_VAR
               o();
             END_PROGRAM"
        ),
        "Outer",
    );
    assert_eq!(
        outcome.statements,
        ["assign v0^.f0.f0 (read i32s v0^.f1)\nfb-call v0^.f0 pou1"]
    );
}

/// REQ-LOW-lowering-069: a string output is assigned to its target as a
/// string is, from the instance's field.
#[test]
fn lower_statement_when_block_has_string_output_then_assigned_as_string() {
    let outcome = lower(
        "FUNCTION_BLOCK Named
           VAR_INPUT n : DINT; END_VAR
           VAR_OUTPUT s : STRING[8]; w : WSTRING; END_VAR
           s := 'a';
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR f : Named; t : STRING[4]; u : WSTRING; END_VAR
           f(n := 1, s => t, w => u);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [[
            "assign v0^.f0.f0 (const i32s 1)",
            "fb-call v0^.f0 pou1",
            "assign-str v0^.f1 (read string[8] v0^.f0.f1)",
            "assign-str v0^.f2 (read wstring[254] v0^.f0.f2)",
        ]
        .join("\n")]
    );
}

/// REQ-LOW-lowering-069: an input of a function block type is stored as an
/// instance assigned to the field is, by a `Copy` of the whole instance
/// (REQ-LOW-lowering-061), whether the call binds it or a statement assigns
/// it.
#[test]
fn lower_statement_when_instance_input_then_copied_to_field() {
    let outcome = lower(
        &format!(
            "{BLOCK}
             FUNCTION_BLOCK OUTER VAR_INPUT inner : FB; t : TON; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR f : FB; g : OUTER; u : TON; END_VAR
               g(inner := f, t := u);
               g.inner := f;
             END_PROGRAM"
        ),
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "copy v0^.f1.f0 v0^.f0\ncopy v0^.f1.f1 v0^.f2\nfb-call v0^.f1 pou3",
            "copy v0^.f1.f0 v0^.f0",
        ]
    );
}

/// REQ-LOW-lowering-195: a function block that refers to itself through a
/// reference field, and one that refers to another that refers back to it,
/// lower: the program's call statements and the blocks' bodies.
#[test]
fn lower_statement_when_block_refers_to_itself_through_reference_then_lowered() {
    let outcome = lower_bodies(
        "FUNCTION_BLOCK Node VAR_INPUT next : REF_TO Node; v : DINT; END_VAR
           VAR_OUTPUT o : DINT; END_VAR
           o := v * 2;
         END_FUNCTION_BLOCK
         FUNCTION_BLOCK Ping VAR_INPUT peer : REF_TO Pong; END_VAR END_FUNCTION_BLOCK
         FUNCTION_BLOCK Pong VAR_INPUT peer : REF_TO Ping; END_VAR END_FUNCTION_BLOCK
         PROGRAM main VAR a : Node; b : Node; k : DINT; pi : Ping; po : Pong; END_VAR
           b(v := 3);
           a(next := REF(b), v := 1);
           k := b.o;
           pi(peer := REF(po));
         END_PROGRAM",
        &["main", "Node"],
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f1.f1 (const i32s 3)\nfb-call v0^.f1 pou1",
            "assign v0^.f0.f0 (ref_to v0^.f1)\nassign v0^.f0.f1 (const i32s 1)\nfb-call v0^.f0 pou1",
            "assign v0^.f2 (read i32s v0^.f1.f2)",
            "assign v0^.f3.f0 (ref_to v0^.f4)\nfb-call v0^.f3 pou3",
            "assign v1^.f2 (mul i32s (read i32s v1^.f1) (const i32s 2))",
        ]
    );
}

/// REQ-LOW-lowering-069: an output of a function block type is stored as an
/// instance assigned from the field is, by a `Copy` of the whole instance
/// (REQ-LOW-lowering-061), whether the call stores it or a statement reads
/// it.
#[test]
fn lower_statement_when_instance_output_then_copied_from_field() {
    let outcome = lower(
        &format!(
            "{BLOCK}
             FUNCTION_BLOCK OUTER VAR_OUTPUT ob : FB; t : TON; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR f : FB; g : OUTER; u : TON; END_VAR
               g(ob => f, t => u);
               f := g.ob;
             END_PROGRAM"
        ),
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "fb-call v0^.f1 pou3\ncopy v0^.f0 v0^.f1.f0\ncopy v0^.f2 v0^.f1.f1",
            "copy v0^.f0 v0^.f1.f0",
        ]
    );
}
