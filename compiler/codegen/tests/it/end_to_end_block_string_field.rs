//! End-to-end tests for the `STRING` and `WSTRING` fields of a function
//! block, which each instance keeps in a run of the data region of its own
//! with its header written before the first scan (REQ-LOW-codegen-228,
//! ADR-0068): the block's body and methods read and write them, and a
//! caller, a call's input or output and a copy of a whole instance copy into
//! and out of them by value (REQ-LOW-codegen-229).
//!
//! A test that writes through one instance reads another of the same block
//! too, which shows the instances do not share a run, and calls the block
//! more than once, which shows a field keeps its value between calls.

use crate::common::{assert_run, assert_run_with, Value};
use crate::compile_body::options;

// The program of issue 2865: an output string the body writes, read after
// the call beside an output integer.
#[test]
fn end_to_end_when_block_writes_string_output_then_caller_reads_it() {
    assert_run::<Value>(
        "
FUNCTION_BLOCK OUTER
  VAR_OUTPUT y : INT; t : STRING; END_VAR
  y := 3; t := 'hi';
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : OUTER; r : INT; s : STRING; END_VAR
  o(); r := o.y; s := o.t;
END_PROGRAM
",
        &[("r", 3.into()), ("s", "hi".into())],
    );
}

// An output stored by the call (`=>`) and a wide string output.
#[test]
fn end_to_end_when_block_writes_string_and_wide_string_outputs_then_call_stores_them() {
    assert_run::<Value>(
        "
FUNCTION_BLOCK B
  VAR_INPUT w : WSTRING[5]; END_VAR
  VAR_OUTPUT t : STRING[8]; u : WSTRING[8]; END_VAR
  t := 'ab'; u := CONCAT(w, \"!\");
END_FUNCTION_BLOCK

PROGRAM main
  VAR b : B; s : STRING[8]; v : WSTRING[8]; u : WSTRING[8]; END_VAR
  b(w := \"hey\", t => s, u => v);
  u := b.u;
END_PROGRAM
",
        &[
            ("s", "ab".into()),
            ("v", "hey!".into()),
            ("u", "hey!".into()),
        ],
    );
}

// A local string keeps its value between calls, and each instance keeps its
// own: `g` does not see what `f` appended.
#[test]
fn end_to_end_when_block_appends_to_local_string_then_each_instance_keeps_its_own() {
    assert_run::<Value>(
        "
FUNCTION_BLOCK ACC
  VAR_INPUT c : STRING[1]; END_VAR
  VAR_OUTPUT n : INT; END_VAR
  VAR text : STRING[10]; END_VAR
  text := CONCAT(text, c);
  n := LEN(text);
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : ACC; g : ACC; nf : INT; ng : INT; END_VAR
  f(c := 'a');
  g(c := 'x');
  f(c := 'b');
  f(c := 'c');
  nf := f.n;
  ng := g.n;
END_PROGRAM
",
        &[("nf", 3.into()), ("ng", 1.into())],
    );
}

// An input string reaches the body, whether the call stores it or the
// caller writes the field before a separate call, and a later call without
// the input sees the value the field kept.
#[test]
fn end_to_end_when_block_reads_string_input_then_sees_value_passed_in() {
    assert_run::<Value>(
        "
FUNCTION_BLOCK B
  VAR_INPUT i : STRING[8]; END_VAR
  VAR_OUTPUT n : INT; f : INT; END_VAR
  n := LEN(i);
  f := FIND(i, 'c');
END_FUNCTION_BLOCK

PROGRAM main
  VAR a : B; b : B; na : INT; fa : INT; nb : INT; nb2 : INT; END_VAR
  a(i := 'abcde');
  b.i := 'xyz';
  b();
  na := a.n;
  fa := a.f;
  nb := b.n;
  b();
  nb2 := b.n;
END_PROGRAM
",
        &[
            ("na", 5.into()),
            ("fa", 3.into()),
            ("nb", 3.into()),
            ("nb2", 3.into()),
        ],
    );
}

// A string input passed on each iteration of a loop takes no more temporary
// buffers than one call does.
#[test]
fn end_to_end_when_block_called_with_string_input_in_loop_then_runs() {
    assert_run::<Value>(
        "
FUNCTION_BLOCK B
  VAR_INPUT i : STRING[4]; END_VAR
  VAR_OUTPUT t : STRING[16]; END_VAR
  t := CONCAT(t, i);
END_FUNCTION_BLOCK

PROGRAM main
  VAR b : B; k : INT; s : STRING[16]; END_VAR
  FOR k := 1 TO 5 DO
    b(i := 'ab');
  END_FOR;
  s := b.t;
END_PROGRAM
",
        &[("s", "ababababab".into())],
    );
}

// A string field starts at its starting value, and a value longer than its
// capacity is cut to it.
#[test]
fn end_to_end_when_string_field_has_starting_value_and_capacity_then_starts_there_and_is_cut() {
    assert_run::<Value>(
        "
FUNCTION_BLOCK B
  VAR_OUTPUT o : STRING[8]; END_VAR
  VAR k : STRING[3] := 'ab'; END_VAR
  o := k;
  k := 'abcdef';
END_FUNCTION_BLOCK

PROGRAM main
  VAR b : B; first : STRING[8]; second : STRING[8]; END_VAR
  b(o => first);
  b(o => second);
END_PROGRAM
",
        &[("first", "ab".into()), ("second", "abc".into())],
    );
}

// A constant string field is read whole, not only by its folded length.
#[test]
fn end_to_end_when_block_reads_constant_string_field_then_its_value() {
    assert_run::<Value>(
        "
FUNCTION_BLOCK fb
  VAR_OUTPUT copy_out : STRING; END_VAR
  VAR CONSTANT s : STRING := 'abcde'; END_VAR
  copy_out := s;
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : fb; c : STRING; END_VAR
  f(); c := f.copy_out;
END_PROGRAM
",
        &[("c", "abcde".into())],
    );
}

// The string field of an instance that a field of the block holds, with a
// starting value, read in the block's body through the held instance.
#[test]
fn end_to_end_when_held_instance_writes_string_output_then_holder_reads_it() {
    assert_run::<Value>(
        "
FUNCTION_BLOCK INNER
  VAR_INPUT x : STRING[4]; END_VAR
  VAR_OUTPUT t : STRING[10] := 'q'; END_VAR
  t := CONCAT(t, x);
END_FUNCTION_BLOCK

FUNCTION_BLOCK OUTER
  VAR i : INNER; END_VAR
  VAR_OUTPUT y : STRING[10]; END_VAR
  i(x := 'w');
  y := i.t;
END_FUNCTION_BLOCK

PROGRAM main
  VAR a : OUTER; b : OUTER; ya : STRING[10]; yb : STRING[10]; END_VAR
  a(); a(); b();
  ya := a.y;
  yb := b.y;
END_PROGRAM
",
        &[("ya", "qww".into()), ("yb", "qw".into())],
    );
}

// A copy of a whole instance copies its strings, and leaves them apart: a
// later call of the copy does not change the instance copied from.
#[test]
fn end_to_end_when_instance_with_string_field_copied_then_copy_has_its_own_string() {
    assert_run::<Value>(
        "
FUNCTION_BLOCK B
  VAR_INPUT i : STRING[4]; END_VAR
  VAR_OUTPUT t : STRING[8]; END_VAR
  t := CONCAT(t, i);
END_FUNCTION_BLOCK

PROGRAM main
  VAR b : B; c : B; sb : STRING[8]; sc : STRING[8]; END_VAR
  b(i := 'x');
  c := b;
  c(i := 'y');
  sb := b.t;
  sc := c.t;
END_PROGRAM
",
        &[("sb", "x".into()), ("sc", "xy".into())],
    );
}

// A method reads and writes a string field of its block, on the instance it
// is called on; a block that inherits the method runs its own copy of it on
// its own instance, from its body.
#[test]
fn end_to_end_when_method_appends_to_string_field_then_instance_keeps_it() {
    assert_run_with::<Value>(
        "
FUNCTION_BLOCK F
  VAR s : STRING[16] := 'ab'; END_VAR
  METHOD M : INT
    s := CONCAT(s, 'z');
    M := LEN(s);
  END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK H EXTENDS F
  VAR_OUTPUT q : INT; END_VAR
  q := M();
END_FUNCTION_BLOCK

PROGRAM main
  VAR f : F; g : F; h : H; r : INT; rg : INT; rh : INT; END_VAR
  r := f.M();
  r := f.M();
  rg := g.M();
  h();
  rh := h.q;
END_PROGRAM
",
        &options(),
        &[("r", 4.into()), ("rg", 3.into()), ("rh", 3.into())],
    );
}

// A reference to a string field, taken and followed in the block's body,
// reads and writes the instance's string.
#[test]
fn end_to_end_when_body_writes_string_field_through_reference_then_field_changes() {
    assert_run_with::<Value>(
        "
FUNCTION_BLOCK B
  VAR_OUTPUT t : STRING := 'abe'; before : STRING; f : INT; END_VAR
  VAR r : REF_TO STRING; END_VAR
  r := REF(t);
  before := r^;
  r^ := 'zz';
  f := FIND(t, 'z');
END_FUNCTION_BLOCK

PROGRAM main
  VAR b : B; s : STRING; before : STRING; f : INT; END_VAR
  b(); s := b.t; before := b.before; f := b.f;
END_PROGRAM
",
        &options(),
        &[
            ("s", "zz".into()),
            ("before", "abe".into()),
            ("f", 1.into()),
        ],
    );
}
