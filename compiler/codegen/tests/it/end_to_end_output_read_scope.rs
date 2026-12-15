//! End-to-end tests of a scalar output of a function or method, bound with
//! `=>`, read by a call in the body of a function block, a method or a
//! function (REQ-LOW-codegen-228). The VM checks a `LOAD_VAR` against the
//! scope of the body that runs it, which in those bodies does not cover the
//! callee's variables, so the output is read through a reference to the
//! callee's variable, as it is in a program's body.

use ironplc_container::{opcode, ConstantIndex, Container, FunctionId};
use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::{assert_run_with, parse_and_compile};

/// `F` gives `a + P` and outputs whether `a` is more than one.
const FUNCTION: &str = "
FUNCTION F : LREAL
VAR_INPUT a : LREAL; P : LREAL; END_VAR
VAR_OUTPUT c : BOOL; END_VAR
c := a > 1.0;
F := a + P;
END_FUNCTION
";

/// The program that calls `OUTER` with `x := 3.0` and keeps its `y` and
/// `cl`, which a correct `F` makes 4 and TRUE.
const MAIN: &str = "
PROGRAM main
VAR o : OUTER; r : LREAL; b : BOOL; END_VAR
o(x := 3.0); r := o.y; b := o.cl;
END_PROGRAM
";

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// Runs `source` and asserts that `r` is 4 and `b` TRUE.
fn assert_four_and_true(source: &str, options: &CompilerOptions) {
    assert_run_with::<f64>(source, options, &[("r", 4.0)]);
    assert_run_with::<i64>(source, options, &[("b", 1)]);
}

/// A block whose body is `body`, with input `x`, outputs `y` and `cl` and a
/// local `c`.
fn outer(body: &str) -> String {
    format!(
        "{FUNCTION}
FUNCTION_BLOCK OUTER
VAR_INPUT x : LREAL; END_VAR
VAR_OUTPUT y : LREAL; cl : BOOL; END_VAR
VAR c : BOOL; END_VAR
{body}
END_FUNCTION_BLOCK
{MAIN}"
    )
}

/// REQ-LOW-codegen-228: the issue's program, every argument named.
#[test]
fn end_to_end_when_block_reads_function_output_by_name_then_output_stored() {
    let source = outer("y := F(a := x, P := 1.0, c => c);\ncl := c;");
    assert_four_and_true(&source, &CompilerOptions::default());
}

#[test]
fn end_to_end_when_block_reads_function_output_with_positional_argument_then_output_stored() {
    let source = outer("y := F(x, P := 1.0, c => c);\ncl := c;");
    assert_four_and_true(&source, &twincat());
}

#[test]
fn end_to_end_when_block_calls_function_as_statement_then_output_stored() {
    let source = outer("F(a := x, P := 1.0, c => cl);\ny := x + 1.0;");
    assert_four_and_true(&source, &twincat());
}

#[test]
fn end_to_end_when_method_reads_function_output_then_output_stored() {
    let source = format!(
        "{FUNCTION}
FUNCTION_BLOCK OUTER
VAR_OUTPUT y : LREAL; cl : BOOL; END_VAR
METHOD Run
VAR_INPUT x : LREAL; END_VAR
y := F(a := x, P := 1.0, c => cl);
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR o : OUTER; r : LREAL; b : BOOL; END_VAR
o.Run(x := 3.0); r := o.y; b := o.cl;
END_PROGRAM
"
    );
    assert_four_and_true(&source, &twincat());
}

#[test]
fn end_to_end_when_function_reads_function_output_then_output_stored() {
    let source = format!(
        "{FUNCTION}
FUNCTION G : LREAL
VAR_INPUT x : LREAL; END_VAR
VAR_OUTPUT cl : BOOL; END_VAR
G := F(a := x, P := 1.0, c => cl);
END_FUNCTION
PROGRAM main
VAR r : LREAL; b : BOOL; END_VAR
r := G(x := 3.0, cl => b);
END_PROGRAM
"
    );
    assert_four_and_true(&source, &CompilerOptions::default());
}

#[test]
fn end_to_end_when_block_reads_method_output_then_output_stored() {
    let source = "
FUNCTION_BLOCK INNER
METHOD M : LREAL
VAR_INPUT a : LREAL; END_VAR
VAR_OUTPUT q : BOOL; END_VAR
q := a > 1.0;
M := a + 1.0;
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK OUTER
VAR_INPUT x : LREAL; END_VAR
VAR_OUTPUT y : LREAL; cl : BOOL; END_VAR
VAR i : INNER; END_VAR
y := i.M(a := x, q => cl);
END_FUNCTION_BLOCK
"
    .to_owned()
        + MAIN;
    assert_four_and_true(&source, &twincat());
}

/// The instructions of the body of function `id`, as opcodes with their
/// operands.
fn instructions(container: &Container, id: u16) -> Vec<(u8, Vec<u8>)> {
    let bytecode = container
        .code
        .get_function_bytecode(FunctionId::new(id))
        .unwrap();
    opcode::decode_body(bytecode)
        .map(|instruction| {
            let instruction = instruction.unwrap();
            (instruction.opcode, instruction.operands.to_vec())
        })
        .collect()
}

/// REQ-LOW-codegen-228: the read of an output after `CALL` is
/// `LOAD_CONST_I64` of the reference to the callee's variable, then
/// `LOAD_INDIRECT`, then the store to its target.
#[test]
fn compile_when_output_read_after_call_then_load_const_i64_of_slot_then_load_indirect() {
    let source = format!(
        "{FUNCTION}
PROGRAM main
VAR r : LREAL; b : BOOL; END_VAR
r := F(a := 3.0, P := 1.0, c => b);
END_PROGRAM
"
    );
    let container = parse_and_compile(&source, &CompilerOptions::default());

    // Function 0 is the init function and 1 the scan.
    let scan = instructions(&container, 1);
    let call = scan
        .iter()
        .position(|(op, _)| *op == opcode::CALL)
        .expect("the scan calls the function");
    let read: Vec<u8> = scan[call + 1..call + 4].iter().map(|(op, _)| *op).collect();
    assert_eq!(
        read,
        vec![
            opcode::LOAD_CONST_I64,
            opcode::LOAD_INDIRECT,
            opcode::STORE_VAR_I32
        ],
        "{scan:x?}"
    );
    let constant = &scan[call + 1].1;
    let reference = container
        .constant_pool
        .get_i64(ConstantIndex::new(u16::from_le_bytes([
            constant[0],
            constant[1],
        ])))
        .expect("the reference is in the constant pool");
    let output = container
        .debug_section
        .as_ref()
        .unwrap()
        .var_names
        .iter()
        .find(|var| var.name == "c")
        .expect("F's output has a name");
    assert_eq!(reference, i64::from(output.var_index));
}
