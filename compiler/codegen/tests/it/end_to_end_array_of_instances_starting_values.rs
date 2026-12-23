//! End-to-end tests of the starting values inside an element of an array of
//! function block instances: of a string field, and of a field of an
//! instance the element holds, which `init` and a prologue store at the data
//! offset the element's constant subscripts give (REQ-LOW-codegen-231,
//! REQ-LOW-codegen-232), and a string field of an element read and written
//! from outside it.

use ironplc_parser::options::CompilerOptions;

use crate::common::{run_scans, FromValue};

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_array_element_fb_call: true,
        allow_function_fb_instances: true,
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

/// A block whose string starts at `'x'` and grows by `'y'` on each call
/// whose input is 2, and whose output is its length.
const NAMED: &str = "
FUNCTION_BLOCK NAMED
VAR_INPUT v : INT; END_VAR
VAR name : STRING[20] := 'x'; END_VAR
VAR_OUTPUT n : INT; label : STRING[20]; END_VAR
    IF v = 2 THEN
        name := CONCAT(name, 'y');
    END_IF;
    n := LEN(name);
    label := name;
END_FUNCTION_BLOCK
";

#[test]
fn end_to_end_when_element_has_string_starting_value_then_each_element_starts_with_it() {
    let source = format!(
        "{NAMED}
PROGRAM main
VAR arr : ARRAY[1..2] OF NAMED; a : INT; b : INT; END_VAR
arr[2](v := 2);
arr[1](v := 1);
a := arr[2].n;
b := arr[1].n;
END_PROGRAM"
    );

    assert_eq!(
        two_scans::<i64>(&source, &["a", "b"]),
        [vec![2, 1], vec![3, 1]]
    );
}

#[test]
fn end_to_end_when_string_output_of_element_read_then_element_string() {
    let source = format!(
        "{NAMED}
PROGRAM main
VAR arr : ARRAY[1..2] OF NAMED; i : INT := 2; same : BOOL; END_VAR
arr[i](v := 2);
same := arr[i].label = 'xy';
END_PROGRAM"
    );

    assert_eq!(two_scans::<i64>(&source, &["same"]), [vec![1], vec![0]]);
}

/// A block that holds a timer with a starting value, and gives out its
/// preset time and a count that starts at 7.
const OUTER: &str = "
FUNCTION_BLOCK OUTER
VAR t : TON := (PT := T#5ms); n : INT := 7; END_VAR
VAR_OUTPUT preset : BOOL; c : INT; END_VAR
    preset := t.PT = T#5ms;
    n := n + 1;
    c := n;
END_FUNCTION_BLOCK
";

#[test]
fn end_to_end_when_element_holds_instance_with_starting_value_then_element_starts_with_it() {
    let source = format!(
        "{OUTER}
FUNCTION_BLOCK HOLDER
VAR inner : ARRAY[1..2] OF OUTER; END_VAR
VAR_OUTPUT preset : BOOL; END_VAR
    inner[2]();
    preset := inner[2].preset;
END_FUNCTION_BLOCK

PROGRAM main
VAR arr : ARRAY[1..2] OF OUTER; h : HOLDER; a : BOOL; b : BOOL; c : INT; END_VAR
arr[1]();
a := arr[1].preset;
c := arr[1].c;
h();
b := h.preset;
END_PROGRAM"
    );

    assert_eq!(
        two_scans::<i64>(&source, &["a", "b", "c"]),
        [vec![1, 1, 8], vec![1, 1, 9]]
    );
}

/// REQ-LOW-codegen-202: an array of instances in a program's `VAR_TEMP`
/// starts again on every scan with its starting values, those of the
/// instances its elements hold included.
#[test]
fn end_to_end_when_var_temp_element_holds_instance_with_starting_value_then_starts_again() {
    let source = format!(
        "{OUTER}
PROGRAM main
VAR_TEMP arr : ARRAY[1..2] OF OUTER; END_VAR
VAR a : BOOL; c : INT; END_VAR
arr[2]();
a := arr[2].preset;
c := arr[2].c;
END_PROGRAM"
    );

    assert_eq!(
        two_scans::<i64>(&source, &["a", "c"]),
        [vec![1, 8], vec![1, 8]]
    );
}

#[test]
fn end_to_end_when_function_declares_holder_with_element_starting_values_then_each_call() {
    let source = "
FUNCTION_BLOCK CNT
VAR_INPUT inc : INT := 1; END_VAR
VAR_OUTPUT q : INT; END_VAR
    q := q + inc;
END_FUNCTION_BLOCK

FUNCTION_BLOCK HOLDER
VAR arr : ARRAY[1..2] OF CNT := [(inc := 5)]; END_VAR
VAR_OUTPUT r : INT; END_VAR
    arr[1]();
    arr[2]();
    r := arr[1].q * 10 + arr[2].q;
END_FUNCTION_BLOCK

FUNCTION F : INT
VAR h : HOLDER; END_VAR
    h();
    h();
    F := h.r;
END_FUNCTION

PROGRAM main
VAR x : INT; END_VAR
x := F();
END_PROGRAM";

    assert_eq!(two_scans::<i64>(source, &["x"]), [vec![102], vec![102]]);
}
