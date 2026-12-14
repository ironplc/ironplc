//! Bytecode tests of a function declared without a return type
//! (REQ-LOW-codegen-226): its body, and an early `RETURN` in it, end in
//! `RET_VOID`, and a statement that calls it emits no `POP` after `CALL`,
//! which leaves nothing.

use ironplc_container::{opcode, Container, FunctionId};
use ironplc_parser::options::CompilerOptions;

use crate::common::parse_and_compile;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_function_call_statement: true,
        allow_function_without_return_type: true,
        ..CompilerOptions::default()
    }
}

/// The opcodes of the body of function `id`, in order.
fn opcodes(container: &Container, id: u16) -> Vec<u8> {
    let bytecode = container
        .code
        .get_function_bytecode(FunctionId::new(id))
        .unwrap();
    opcode::decode_body(bytecode)
        .map(|instruction| instruction.unwrap().opcode)
        .collect()
}

const SOURCE: &str = "
FUNCTION BumpBelow
VAR_INPUT limit : DINT; END_VAR
VAR_IN_OUT n : DINT; END_VAR
    IF n >= limit THEN
        RETURN;
    END_IF;
    n := n + 1;
END_FUNCTION
PROGRAM main
VAR count : DINT; END_VAR
    BumpBelow(limit := 3, n := count);
END_PROGRAM
";

#[test]
fn compile_when_function_without_return_type_then_returns_with_ret_void() {
    let container = parse_and_compile(SOURCE, &options());

    // Function 0 is the init function and 1 the scan; the user function
    // follows.
    let function = opcodes(&container, 2);
    assert!(!function.contains(&opcode::RET), "{function:x?}");
    assert_eq!(
        function
            .iter()
            .filter(|op| **op == opcode::RET_VOID)
            .count(),
        2,
        "the early RETURN and the end of the body: {function:x?}"
    );
    assert_eq!(function.last(), Some(&opcode::RET_VOID));
}

#[test]
fn compile_when_function_without_return_type_called_as_statement_then_no_pop() {
    let container = parse_and_compile(SOURCE, &options());

    let scan = opcodes(&container, 1);
    let call = scan
        .iter()
        .position(|op| *op == opcode::CALL)
        .expect("the scan calls the function");
    assert_ne!(scan.get(call + 1), Some(&opcode::POP), "{scan:x?}");
}
