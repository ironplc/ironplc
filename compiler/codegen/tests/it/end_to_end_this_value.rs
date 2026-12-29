//! End-to-end tests for `THIS` used as a value, a pointer to the instance the
//! body runs on. The bytecode backend has no reference to that instance until
//! function block fields are addressed in place (issue 2120); until then each
//! use is P9999.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::try_parse_and_compile;

#[rstest]
#[case::assigned("suite := THIS;")]
#[case::assigned_to_element("suites[1] := THIS;")]
#[case::compared("same := suite = THIS;")]
#[case::passed_to_function("same := F_IsSuite(THIS);")]
fn end_to_end_when_this_is_value_then_p9999(#[case] statement: &str) {
    let source = format!(
        "
VAR_GLOBAL
    suite : POINTER TO FB_Suite;
    suites : ARRAY[1..4] OF POINTER TO FB_Suite;
END_VAR
FUNCTION F_IsSuite : BOOL
VAR_INPUT
    p : POINTER TO FB_Suite;
END_VAR
    F_IsSuite := TRUE;
END_FUNCTION
FUNCTION_BLOCK FB_Suite
VAR
    same : BOOL;
END_VAR
METHOD Register
    {statement}
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    s : FB_Suite;
END_VAR
    s.Register();
END_PROGRAM"
    );
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);

    let error = try_parse_and_compile(&source, &options).expect_err("expected P9999");

    assert_eq!("P9999", error.code);
}
