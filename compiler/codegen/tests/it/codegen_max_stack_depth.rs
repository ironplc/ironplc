//! Codegen tests for `header.max_stack_depth` when function blocks call
//! function blocks (REQ-LOW-codegen-228).
//!
//! The VM sizes one shared operand stack from the header's depth, and
//! `FB_CALL` does not fold its block's depth into the caller's, so the header
//! must cover the program body and every block body on the deepest path of
//! block calls at once. The VM tests in `end_to_end_nested_block_stack.rs`
//! show the programs run; these pin the number the header carries.

use ironplc_container::{Container, FunctionId};
use ironplc_parser::options::CompilerOptions;

use crate::common::try_parse_and_compile;

fn compile(source: &str) -> Container {
    try_parse_and_compile(source, &CompilerOptions::default()).unwrap()
}

/// The depth of the program body `o();` or `s(); d();`: the instance each
/// `FB_CALL` takes. The scan function's entry in the container carries the
/// depth of the whole path, so the body's own depth is not read back from it.
const PROGRAM_BODY_DEPTH: u16 = 1;

/// The depth each function block body reports, in function id order.
fn block_body_depths(container: &Container) -> Vec<u16> {
    container
        .code
        .functions
        .iter()
        .filter(|f| f.function_id != FunctionId::INIT && f.function_id != FunctionId::SCAN)
        .map(|f| f.max_stack_depth)
        .collect()
}

/// REQ-LOW-codegen-228: blocks nested three deep, each called only from the
/// one above, make the header's depth the sum of the program body's and every
/// block body's (7, where the program body and the deepest block body alone
/// give 5).
#[test]
fn compile_when_blocks_nested_three_deep_then_max_stack_depth_is_sum_of_bodies() {
    let source = "
FUNCTION_BLOCK INNER
  VAR_INPUT x : LREAL; END_VAR
  VAR_OUTPUT y : LREAL; END_VAR
  y := x * 2.0 + (x * 3.0 + x * 4.0);
END_FUNCTION_BLOCK

FUNCTION_BLOCK MIDDLE
  VAR i : INNER; END_VAR
  i();
END_FUNCTION_BLOCK

FUNCTION_BLOCK OUTER
  VAR m : MIDDLE; END_VAR
  m();
END_FUNCTION_BLOCK

PROGRAM main
  VAR o : OUTER; END_VAR
  o();
END_PROGRAM
";
    let container = compile(source);
    let depths = block_body_depths(&container);
    assert_eq!(depths.len(), 3);

    assert_eq!(
        container.header.max_stack_depth,
        PROGRAM_BODY_DEPTH + depths.iter().sum::<u16>()
    );
}

/// REQ-LOW-codegen-228: a program that calls two blocks side by side makes
/// the header's depth the program body's and the deeper block body's, not
/// both blocks'.
#[test]
fn compile_when_blocks_called_side_by_side_then_max_stack_depth_counts_deeper_only() {
    let source = "
FUNCTION_BLOCK SHALLOW
  VAR_OUTPUT y : LREAL; END_VAR
  y := 1.0;
END_FUNCTION_BLOCK

FUNCTION_BLOCK DEEP
  VAR_INPUT x : LREAL; END_VAR
  VAR_OUTPUT y : LREAL; END_VAR
  y := x * 2.0 + (x * 3.0 + x * 4.0);
END_FUNCTION_BLOCK

PROGRAM main
  VAR s : SHALLOW; d : DEEP; END_VAR
  s();
  d();
END_PROGRAM
";
    let container = compile(source);
    let deepest_block = block_body_depths(&container).into_iter().max().unwrap();

    assert_eq!(
        container.header.max_stack_depth,
        PROGRAM_BODY_DEPTH + deepest_block
    );
}
