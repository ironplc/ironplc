//! End-to-end tests of a function block instance a function declares in
//! `VAR` or `VAR_TEMP`, which `--allow-function-fb-instances` accepts. It
//! starts each call of the function in its initial state
//! (REQ-LOW-codegen-202), and the function may call it and its methods.

use ironplc_parser::options::CompilerOptions;

use crate::common::{run_scans, FromValue};

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_function_fb_instances: true,
        allow_var_temp_fb_instances: true,
        allow_fb_inheritance: true,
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

/// A block whose output counts its calls, and a method that adds to it.
const COUNTER: &str = "
FUNCTION_BLOCK Counter
  VAR_OUTPUT count : INT := 10; END_VAR
  METHOD Add
    VAR_INPUT n : INT; END_VAR
    count := count + n;
  END_METHOD
  count := count + 1;
END_FUNCTION_BLOCK
";

/// The function calls its instance twice, which keeps its state between the
/// two calls, and is called twice a scan, each call starting the instance
/// again from its starting value.
#[test]
fn end_to_end_when_function_calls_local_instance_then_starts_again_each_call() {
    let source = format!(
        "{COUNTER}
FUNCTION Twice : INT
  VAR c : Counter; END_VAR
  c();
  c();
  Twice := c.count;
END_FUNCTION

PROGRAM main
  VAR first : INT; second : INT; END_VAR
  first := Twice();
  second := Twice();
END_PROGRAM
"
    );
    assert_eq!(
        two_scans::<i64>(&source, &["first", "second"]),
        [vec![12, 12], vec![12, 12]]
    );
}

/// A function calls a method on its instance, whose body is compiled before
/// the function's.
#[test]
fn end_to_end_when_function_calls_method_on_local_instance_then_method_runs() {
    let source = format!(
        "{COUNTER}
FUNCTION AddFive : INT
  VAR c : Counter; END_VAR
  c.Add(n := 5);
  AddFive := c.count;
END_FUNCTION

PROGRAM main
  VAR r : INT; END_VAR
  r := AddFive();
END_PROGRAM
"
    );
    assert_eq!(two_scans::<i64>(&source, &["r"]), [vec![15], vec![15]]);
}

/// A function's `VAR_TEMP` instance starts again on every call, as its
/// `VAR` instance does.
#[test]
fn end_to_end_when_function_var_temp_instance_then_starts_again_each_call() {
    let source = format!(
        "{COUNTER}
FUNCTION Once : INT
  VAR_TEMP c : Counter; END_VAR
  c();
  Once := c.count;
END_FUNCTION

PROGRAM main
  VAR r : INT; END_VAR
  r := Once();
END_PROGRAM
"
    );
    assert_eq!(two_scans::<i64>(&source, &["r"]), [vec![11], vec![11]]);
}
