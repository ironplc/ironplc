//! A function block that declares a method with a variable-length array
//! parameter (`ARRAY[*] OF INT`) compiles, and its other methods run. A call
//! of such a method is not compiled yet.

use ironplc_parser::options::CompilerOptions;

use crate::common::Snapshot;

#[test]
fn end_to_end_when_variable_length_array_method_not_called_then_other_methods_run() {
    let source = "
FUNCTION_BLOCK Suite
VAR
    failures : DINT;
END_VAR
METHOD AssertArray
VAR_IN_OUT
    expected : ARRAY[*] OF INT;
    actual : ARRAY[*] OF INT;
END_VAR
VAR
    i : DINT;
END_VAR
    FOR i := LOWER_BOUND(expected, 1) TO UPPER_BOUND(expected, 1) DO
        IF expected[i] <> actual[i] THEN
            failures := failures + 1;
        END_IF;
    END_FOR;
END_METHOD
METHOD Fail : DINT
    failures := failures + 1;
    Fail := failures;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    s : Suite;
    r : DINT;
END_VAR
    r := s.Fail() + s.Fail();
END_PROGRAM
";
    let options = CompilerOptions {
        allow_variable_length_arrays: true,
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };

    let snapshot = Snapshot::run(source, &options);

    assert_eq!(snapshot.read_as::<i32>("r"), 3);
}
