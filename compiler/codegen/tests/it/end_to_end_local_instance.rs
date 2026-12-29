//! End-to-end tests of a function block instance that starts again on every
//! call: one a method declares in `VAR` or `VAR_TEMP`, and one a function
//! block or program declares in `VAR_TEMP`. Each call starts it in its
//! initial state: its fields' starting values, those of the instances it
//! holds, to any depth, and a standard block's hidden state
//! (REQ-LOW-codegen-202).

use ironplc_parser::options::CompilerOptions;

use crate::common::{run_scans, FromValue};

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_var_temp_fb_instances: true,
        ..CompilerOptions::default()
    }
}

/// Runs `source` for two scans and returns what `names` read after each.
fn two_scans<T: FromValue>(source: &str, names: &[&str]) -> [Vec<T>; 2] {
    let mut after = [Vec::new(), Vec::new()];
    run_scans(source, &options(), |session| {
        for (time_us, values) in [0, 1000].into_iter().zip(after.iter_mut()) {
            session.scan(time_us).unwrap();
            *values = names.iter().map(|name| session.read_as(name)).collect();
        }
    });
    after
}

/// A block whose output counts its calls.
const COUNTER: &str = "
FUNCTION_BLOCK Counter
  VAR_OUTPUT count : INT; END_VAR
  count := count + 1;
END_FUNCTION_BLOCK
";

#[test]
fn end_to_end_when_method_calls_local_instance_then_reads_its_output() {
    let source = "
FUNCTION_BLOCK Inner
  VAR_INPUT x : LREAL; END_VAR
  VAR_OUTPUT y : LREAL; END_VAR
  y := x * 2.0;
END_FUNCTION_BLOCK

FUNCTION_BLOCK Outer
  VAR_OUTPUT r : LREAL; END_VAR
  METHOD PRIVATE M
    VAR fb : Inner; END_VAR
    fb(x := 3.0);
    r := fb.y;
  END_METHOD
  M();
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : Outer; r : LREAL; END_VAR
  o();
  r := o.r;
END_PROGRAM
";
    assert_eq!(two_scans::<f64>(source, &["r"]), [vec![6.0], vec![6.0]]);
}

/// The method calls its instance twice, which keeps its state between the
/// two calls, and is called twice a scan, each call starting the instance
/// again.
#[test]
fn end_to_end_when_method_local_instance_then_starts_again_each_call() {
    let source = format!(
        "{COUNTER}
FUNCTION_BLOCK Outer
  VAR_OUTPUT first : INT; second : INT; END_VAR
  METHOD Run : INT
    VAR c : Counter; END_VAR
    c();
    c();
    Run := c.count;
  END_METHOD
  first := Run();
  second := Run();
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : Outer; first : INT; second : INT; END_VAR
  o();
  first := o.first;
  second := o.second;
END_PROGRAM
"
    );
    assert_eq!(
        two_scans::<i64>(&source, &["first", "second"]),
        [vec![2, 2], vec![2, 2]]
    );
}

/// A block that holds an instance, which holds a structure and an array
/// with starting values; each call changes every one of them, and a
/// standard block's hidden state. `total` is 29 and `rose` TRUE only when
/// all of them start again.
const NESTED: &str = "
TYPE Pair : STRUCT a : INT; b : INT := 7; END_STRUCT; END_TYPE

FUNCTION_BLOCK Leaf
  VAR_OUTPUT o : INT := 5; END_VAR
  VAR tab : ARRAY[1..3] OF LREAL := [1.5, 2.5, 3.0]; p : Pair := (a := 2); END_VAR
  o := o + 1 + LREAL_TO_INT(tab[3]) + p.a + p.b;
  tab[3] := tab[3] + 10.0;
  p.a := p.a + 100;
END_FUNCTION_BLOCK

FUNCTION_BLOCK Middle
  VAR_OUTPUT total : INT; rose : BOOL; END_VAR
  VAR leaf : Leaf; k : INT := 10; trig : R_TRIG; END_VAR
  leaf();
  k := k + 1;
  total := leaf.o + k;
  trig(CLK := TRUE);
  rose := trig.Q;
END_FUNCTION_BLOCK
";

#[test]
fn end_to_end_when_method_local_instance_holds_instances_then_each_starts_again() {
    let source = format!(
        "{NESTED}
FUNCTION_BLOCK Outer
  VAR_OUTPUT total : INT; rose : BOOL; END_VAR
  METHOD Run
    VAR m : Middle; END_VAR
    m();
    total := m.total;
    rose := m.rose;
  END_METHOD
  Run();
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : Outer; total : INT; rose : BOOL; END_VAR
  o();
  total := o.total;
  rose := o.rose;
END_PROGRAM
"
    );
    assert_eq!(
        two_scans::<i64>(&source, &["total", "rose"]),
        [vec![29, 1], vec![29, 1]]
    );
}

#[test]
fn end_to_end_when_program_var_temp_instance_holds_instances_then_each_starts_again() {
    let source = format!(
        "{NESTED}
PROGRAM main
  VAR total : INT; rose : BOOL; END_VAR
  VAR_TEMP m : Middle; END_VAR
  m();
  total := m.total;
  rose := m.rose;
END_PROGRAM
"
    );
    assert_eq!(
        two_scans::<i64>(&source, &["total", "rose"]),
        [vec![29, 1], vec![29, 1]]
    );
}

/// An instance in the `VAR_TEMP` of a function block and of a method
/// starts again on every call, as one in a program's does.
#[test]
fn end_to_end_when_block_and_method_var_temp_instance_then_starts_again_each_call() {
    let source = format!(
        "{COUNTER}
FUNCTION_BLOCK Outer
  VAR_OUTPUT body : INT; inner : INT; END_VAR
  VAR_TEMP c : Counter; END_VAR
  METHOD Run : INT
    VAR_TEMP mc : Counter; END_VAR
    mc();
    Run := mc.count;
  END_METHOD
  c();
  body := c.count;
  inner := Run();
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : Outer; body : INT; inner : INT; END_VAR
  o();
  body := o.body;
  inner := o.inner;
END_PROGRAM
"
    );
    assert_eq!(
        two_scans::<i64>(&source, &["body", "inner"]),
        [vec![1, 1], vec![1, 1]]
    );
}

/// Methods of two blocks each declare a local named `fb`, of different
/// blocks; each calls its own.
#[test]
fn end_to_end_when_methods_of_blocks_declare_same_named_locals_then_each_calls_its_own() {
    let source = "
FUNCTION_BLOCK One
  VAR_OUTPUT y : INT; END_VAR
  y := 1;
END_FUNCTION_BLOCK

FUNCTION_BLOCK Two
  VAR_OUTPUT y : INT; END_VAR
  y := 2;
END_FUNCTION_BLOCK

FUNCTION_BLOCK S1
  VAR_OUTPUT r : INT; END_VAR
  METHOD M
    VAR fb : One; END_VAR
    fb();
    r := fb.y;
  END_METHOD
  M();
END_FUNCTION_BLOCK

FUNCTION_BLOCK S2
  VAR_OUTPUT r : INT; END_VAR
  METHOD M
    VAR fb : Two; END_VAR
    fb();
    r := fb.y;
  END_METHOD
  M();
END_FUNCTION_BLOCK

PROGRAM main
  VAR s1 : S1; s2 : S2; r1 : INT; r2 : INT; END_VAR
  s1();
  s2();
  r1 := s1.r;
  r2 := s2.r;
END_PROGRAM
";
    assert_eq!(
        two_scans::<i64>(source, &["r1", "r2"]),
        [vec![1, 2], vec![1, 2]]
    );
}

/// The program of #1993: a method's local hides the block's field of the
/// same name for that method's body only, and a later method reaches the
/// field.
#[test]
fn end_to_end_when_method_local_hides_block_field_then_later_method_reaches_field() {
    let source = "
FUNCTION_BLOCK FB_Motor
  VAR_INPUT speed : INT; END_VAR
  VAR_OUTPUT started : INT; seen : INT; END_VAR
  METHOD Start : BOOL
    started := started + 1;
    Start := TRUE;
  END_METHOD
  seen := speed;
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Pump
  VAR_OUTPUT runs : INT; END_VAR
  METHOD Run : BOOL
    runs := runs + 1;
    Run := TRUE;
  END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Holder
  VAR dev : FB_Motor; END_VAR
  VAR_OUTPUT ok : BOOL; pump_runs : INT; started : INT; seen : INT; END_VAR
  METHOD UsePump
    VAR dev : FB_Pump; END_VAR
    ok := dev.Run();
    pump_runs := dev.runs;
  END_METHOD
  METHOD UseMotor
    ok := dev.Start();
    dev(speed := 3);
    started := dev.started;
    seen := dev.seen;
  END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
  VAR h : FB_Holder; ok : BOOL; pump_runs : INT; started : INT; seen : INT; END_VAR
  h.UsePump();
  h.UseMotor();
  ok := h.ok;
  pump_runs := h.pump_runs;
  started := h.started;
  seen := h.seen;
END_PROGRAM
";
    assert_eq!(
        two_scans::<i64>(source, &["ok", "pump_runs", "started", "seen"]),
        [vec![1, 1, 1, 3], vec![1, 1, 2, 3]]
    );
}

/// A method copies its local instance, after a call of it, into a field of
/// its block that holds an instance, which keeps it.
#[test]
fn end_to_end_when_method_copies_local_instance_into_held_field_then_field_keeps_it() {
    let source = format!(
        "{COUNTER}
FUNCTION_BLOCK Outer
  VAR kept : Counter; END_VAR
  VAR_OUTPUT count : INT; END_VAR
  METHOD Keep
    VAR c : Counter; END_VAR
    c();
    c();
    kept := c;
  END_METHOD
  Keep();
  kept();
  count := kept.count;
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : Outer; count : INT; END_VAR
  o();
  count := o.count;
END_PROGRAM
"
    );
    assert_eq!(two_scans::<i64>(&source, &["count"]), [vec![3], vec![3]]);
}

/// Two instances of one block whose starting values differ start from
/// templates of their own, and each starts again from its own on every
/// call.
#[test]
fn end_to_end_when_local_instances_of_one_block_start_differently_then_each_starts_from_its_own() {
    let source = format!(
        "{COUNTER}
FUNCTION_BLOCK Outer
  VAR_OUTPUT from_five : INT; from_zero : INT; END_VAR
  METHOD Run
    VAR five : Counter := (count := 5); zero : Counter; END_VAR
    five();
    zero();
    from_five := five.count;
    from_zero := zero.count;
  END_METHOD
  Run();
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : Outer; from_five : INT; from_zero : INT; END_VAR
  o();
  from_five := o.from_five;
  from_zero := o.from_zero;
END_PROGRAM
"
    );
    assert_eq!(
        two_scans::<i64>(&source, &["from_five", "from_zero"]),
        [vec![6, 1], vec![6, 1]]
    );
}

/// A string in an instance the local holds starts again empty on every
/// call: its header comes with the template. A string with a starting value
/// there is not supported yet (P9999).
#[test]
fn end_to_end_when_local_instance_holds_string_then_string_starts_again_each_call() {
    let source = "
FUNCTION_BLOCK Named
  VAR_OUTPUT length : INT; END_VAR
  VAR name : STRING[10]; END_VAR
  name := CONCAT(name, 'x');
  length := LEN(name);
END_FUNCTION_BLOCK

FUNCTION_BLOCK Holder
  VAR_OUTPUT length : INT; END_VAR
  VAR inner : Named; END_VAR
  inner();
  length := inner.length;
END_FUNCTION_BLOCK

FUNCTION_BLOCK Outer
  VAR_OUTPUT length : INT; END_VAR
  METHOD Run
    VAR h : Holder; END_VAR
    h();
    length := h.length;
  END_METHOD
  Run();
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : Outer; length : INT; END_VAR
  o();
  length := o.length;
END_PROGRAM
";
    assert_eq!(two_scans::<i64>(source, &["length"]), [vec![1], vec![1]]);
}
