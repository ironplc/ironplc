//! Tests of the instructions a call of an element of an array of function
//! block instances compiles to (REQ-LOW-codegen-231).

use ironplc_container::FunctionId;
use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::{bc, compile_analyzed, parse};

/// The bytecode of every function `source` compiles to, one after another.
fn all_code(source: &str) -> Vec<u8> {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let (library, context) = parse(source, &options);
    let container = compile_analyzed(&library, &context, &options).unwrap();
    (0..)
        .map(FunctionId::new)
        .map_while(|id| container.code.get_function_bytecode(id))
        .flatten()
        .copied()
        .collect()
}

/// A call stores its inputs in the element it calls, and calls it, from one
/// offset: the element's subscripts are checked against the array once, not
/// once for each input and again for the call.
#[test]
fn compile_when_element_called_with_inputs_then_subscript_checked_once() {
    let source = "
FUNCTION_BLOCK CNT
VAR_INPUT a : INT; b : INT; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR i : INT; arr : ARRAY[1..3] OF CNT; END_VAR
arr[i](a := 1, b := 2);
END_PROGRAM";
    // `arr` is var:1, and its descriptor the first.
    let check = bc::load_array(1, 0);

    let checks = all_code(source)
        .windows(check.len())
        .filter(|window| *window == check.as_slice())
        .count();

    assert_eq!(checks, 1);
}
