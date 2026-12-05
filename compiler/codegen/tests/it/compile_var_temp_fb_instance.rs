//! A function block instance declared in `VAR_TEMP`, which
//! `--allow-var-temp-fb-instances` lets `check` accept, starts again on every
//! execution of the POU that declares it. Code generation does not start an
//! instance again yet, so `compile` refuses it with a P9999 at the
//! declaration rather than compile an instance that keeps its state.

use crate::common::try_parse_and_compile;
use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

const COUNTER: &str = "
FUNCTION_BLOCK Counter
  VAR_OUTPUT count : INT; END_VAR
  count := count + 1;
END_FUNCTION_BLOCK
";

#[rstest]
#[case::program(
    "
PROGRAM main
  VAR total : INT; END_VAR
  VAR_TEMP counter : Counter; END_VAR
  counter();
  total := counter.count;
END_PROGRAM
"
)]
#[case::function_block(
    "
FUNCTION_BLOCK Outer
  VAR_OUTPUT total : INT; END_VAR
  VAR_TEMP counter : Counter; END_VAR
  counter();
  total := counter.count;
END_FUNCTION_BLOCK

PROGRAM main
  VAR outer : Outer; total : INT; END_VAR
  outer();
  total := outer.total;
END_PROGRAM
"
)]
#[case::method(
    "
FUNCTION_BLOCK Outer
  VAR total : INT; END_VAR
  METHOD Run : INT
    VAR_TEMP counter : Counter; END_VAR
    counter();
    total := counter.count;
    Run := total;
  END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
  VAR outer : Outer; total : INT; END_VAR
  total := outer.Run();
END_PROGRAM
"
)]
fn compile_when_var_temp_fb_instance_then_p9999_at_declaration(#[case] pou: &str) {
    let source = format!("{COUNTER}{pou}");
    let options = CompilerOptions {
        allow_var_temp_fb_instances: true,
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };

    let Err(diagnostic) = try_parse_and_compile(&source, &options) else {
        panic!("the program compiles");
    };

    assert_eq!(diagnostic.code, "P9999");
    let start = source.find("counter : Counter").unwrap();
    let location = &diagnostic.primary.location;
    assert_eq!(
        (location.start, location.end),
        (start, start + "counter".len()),
        "{:?}",
        &source[location.start..location.end]
    );
}
