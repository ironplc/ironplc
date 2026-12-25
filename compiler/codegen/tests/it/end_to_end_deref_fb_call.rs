//! A call of the function block instance a pointer refers to (`p^()`). It
//! compiles once function block fields are addressed in place (issue 2120),
//! as a method call through a pointer does; until then it is P9999, the same
//! problem `p^.M()` reports. The test that it runs the instance's body
//! replaces these once it does.

use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::try_parse_and_compile;

/// The code of the problem compiling a program with `locals` and `body`
/// reports.
fn compile_error(locals: &str, body: &str) -> String {
    let source = format!(
        "
FUNCTION_BLOCK FB_Suite
VAR_INPUT
    IN : BOOL;
END_VAR
VAR
    n : DINT;
END_VAR
    n := n + 1;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    s : FB_Suite;
    {locals}
END_VAR
    {body}
END_PROGRAM
"
    );
    try_parse_and_compile(&source, &CompilerOptions::from_dialect(Dialect::TwinCat))
        .expect_err("expected the call not to compile")
        .code
}

#[test]
fn end_to_end_when_called_through_pointer_then_p9999() {
    assert_eq!(
        "P9999",
        compile_error("p : POINTER TO FB_Suite;", "p := ADR(s); p^();")
    );
}

#[test]
fn end_to_end_when_called_through_pointer_with_input_then_p9999() {
    assert_eq!(
        "P9999",
        compile_error("p : POINTER TO FB_Suite;", "p := ADR(s); p^(IN := TRUE);")
    );
}
