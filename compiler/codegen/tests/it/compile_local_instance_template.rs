//! The templates the initial state of an instance that starts again on
//! every call is copied from (ADR-0074): one for each block and set of
//! starting values, whichever POUs declare an instance of it.

use ironplc_parser::options::CompilerOptions;

use crate::common::try_parse_and_compile;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    }
}

/// `init`, the scan, the block `Counter`, the block `Outer` and its two
/// methods.
const POUS: u16 = 6;

fn functions(locals: &str) -> u16 {
    let source = format!(
        "
FUNCTION_BLOCK Counter
  VAR_OUTPUT count : INT := 1; END_VAR
  count := count + 1;
END_FUNCTION_BLOCK

FUNCTION_BLOCK Outer
  VAR_OUTPUT a : INT; b : INT; END_VAR
  METHOD One
    VAR {locals} END_VAR
    c();
    a := c.count;
  END_METHOD
  METHOD Two
    VAR c : Counter; END_VAR
    c();
    b := c.count;
  END_METHOD
  One();
  Two();
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : Outer; END_VAR
  o();
END_PROGRAM
"
    );
    try_parse_and_compile(&source, &options())
        .expect("the program compiles")
        .header
        .num_functions
}

#[test]
fn compile_when_methods_declare_instances_that_start_alike_then_one_template() {
    assert_eq!(functions("c : Counter;"), POUS + 1);
}

#[test]
fn compile_when_methods_declare_instances_that_start_differently_then_template_each() {
    assert_eq!(functions("c : Counter := (count := 7);"), POUS + 2);
}
