//! Lowering does not lower a call that passes a variable-length array
//! (`ARRAY[*] OF INT`) yet, and leaves out the body of each function and
//! method that takes one (specs/design/variable-length-arrays.md).

use ironplc_analyzer::CompilerOptions;
use spec_test_macro::spec_test;

use crate::test_support::{lower_whole_with, options};

/// A program whose body is `body`, with a block and a function that take a
/// variable-length array.
fn source(body: &str) -> String {
    format!(
        "
FUNCTION Last : DINT
  VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR
  Last := UPPER_BOUND(a, 1);
END_FUNCTION
FUNCTION_BLOCK Base
  METHOD Check : DINT
    VAR_IN_OUT a : ARRAY[*] OF INT; END_VAR
    Check := Last(a := a);
  END_METHOD
  METHOD Plain : DINT
    Plain := 7;
  END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Base
END_FUNCTION_BLOCK
PROGRAM main
  VAR d : Derived; x : ARRAY[1..3] OF INT; n : DINT; END_VAR
  {body}
END_PROGRAM
CONFIGURATION config
  RESOURCE res ON PLC
    TASK t(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM inst WITH t : main;
  END_RESOURCE
END_CONFIGURATION
"
    )
}

fn array_options() -> CompilerOptions {
    CompilerOptions {
        allow_variable_length_arrays: true,
        allow_fb_inheritance: true,
        ..options()
    }
}

/// `Check` calls `Last`, so `Last` is reachable too, and no body of either
/// is lowered.
#[spec_test(REQ_VLA_lowering_001)]
fn lower_program_when_variable_length_arrays_not_called_then_whole_without_their_bodies() {
    let program = lower_whole_with(&source("n := d.Plain();"), &array_options())
        .into_program()
        .expect("nothing calls what takes a variable-length array");

    let pous = program.pous();
    let names: Vec<String> = pous
        .ids()
        .filter_map(|pou| pous.name(pou).map(ToString::to_string))
        .collect();
    assert!(names.iter().any(|name| name.contains("Plain")), "{names:?}");
    assert!(
        !names.iter().any(|name| name.contains("Check")),
        "{names:?}"
    );
    assert!(!names.iter().any(|name| name.contains("Last")), "{names:?}");
}

#[spec_test(REQ_VLA_lowering_002)]
fn lower_program_when_variable_length_array_passed_then_p9999_at_call() {
    for call in [
        "n := Last(a := x);",
        "n := d.Check(a := x);",
        "d.Check(a := x);",
    ] {
        let source = source(call);

        let diagnostics = lower_whole_with(&source, &array_options())
            .into_program()
            .expect_err("the call does not lower");

        let [diagnostic] = diagnostics.as_slice() else {
            panic!("{call}: {diagnostics:?}");
        };
        assert_eq!(diagnostic.code, "P9999", "{call}");
        let span = &diagnostic.primary.location;
        let reported = &source[span.start..span.end];
        assert!(call.contains(reported), "{call}: {reported}");
    }
}
