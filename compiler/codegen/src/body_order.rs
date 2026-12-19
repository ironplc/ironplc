//! The order the bytecode backend compiles the bodies of function blocks
//! and methods in.
//!
//! A call of a method adds the method's stack depth to its caller's, so the
//! method's body is compiled before the body that calls it
//! (`CompileContext::function_stack_depth`). A function's body is compiled
//! before every function block's and method's, since a function calls no
//! method. So each body that calls a method, a function block's or another
//! method's, comes after that method; the bodies are otherwise in the order
//! they are given. IEC 61131-3 forbids recursion, which analysis rejects
//! (P4005), so the calls between bodies form no cycle; one that slipped
//! through is reported by the call graph (`call_graph.rs`).
//!
//! A body is a POU's, or a copy of a method that a function block inherits,
//! which runs for that block (REQ-LOW-codegen-222). A call on the instance
//! the calling body runs on, of a method another block declares, calls the
//! calling block's copy of it.

use std::collections::HashMap;

use ironplc_container::FunctionId;
use ironplc_ir::lowered::{PouId, PouKind, Program};
use ironplc_ir::Diagnostic;

use crate::compile::{CompileContext, CompiledFunction};
use crate::compile_fn::compile_user_function_block;
use crate::compile_method::compile_user_method;
use crate::layout::names::ScopeId;
use crate::layout::{BlockLayout, MethodLayout};
use crate::method_calls::method_calls;

/// A body the backend compiles: the body of the POU `pou`, or, with
/// `copy_for`, its copy for that function block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BodyKey {
    pub(crate) pou: PouId,
    pub(crate) copy_for: Option<PouId>,
}

/// The compiled body of each user function block in `blocks`, in the order
/// `blocks` gives them, and of each of their methods and copies, in the
/// order of their function ids. A body is compiled after each method it
/// calls.
pub(crate) fn compile_blocks(
    program: &Program,
    blocks: Vec<BlockLayout>,
    ctx: &mut CompileContext,
) -> Result<(Vec<CompiledFunction>, Vec<CompiledFunction>), Diagnostic> {
    /// The layout of one body, and whether it is a method's.
    enum Body {
        Block {
            function_id: FunctionId,
            scope: ScopeId,
            num_locals: u16,
        },
        Method(MethodLayout),
    }
    let mut units = Vec::new();
    for layout in blocks {
        let BlockLayout {
            function_id,
            scope,
            num_locals,
            methods,
        } = layout;
        units.push(Body::Block {
            function_id,
            scope,
            num_locals,
        });
        units.extend(methods.into_iter().map(Body::Method));
    }
    let keys: Vec<BodyKey> = units
        .iter()
        .map(|unit| {
            let (scope, copy_for) = match unit {
                Body::Block { scope, .. } => (*scope, None),
                Body::Method(layout) => (layout.scope, layout.copy_for()),
            };
            match scope {
                ScopeId::Pou(pou) => Ok(BodyKey { pou, copy_for }),
                ScopeId::Global => Err(Diagnostic::internal_error()),
            }
        })
        .collect::<Result<_, _>>()?;
    let order = compile_order(program, &keys);
    let mut units: Vec<Option<Body>> = units.into_iter().map(Some).collect();
    let mut compiled: Vec<Option<(bool, CompiledFunction)>> = units.iter().map(|_| None).collect();
    for index in order {
        let Some(unit) = units[index].take() else {
            continue;
        };
        compiled[index] = Some(match unit {
            Body::Block {
                function_id,
                scope,
                num_locals,
            } => (
                false,
                compile_user_function_block(function_id, scope, num_locals, ctx)?,
            ),
            Body::Method(layout) => (true, compile_user_method(layout, ctx)?),
        });
    }
    let mut compiled_fb_bodies = Vec::new();
    let mut compiled_methods = Vec::new();
    for (is_method, function) in compiled.into_iter().flatten() {
        if is_method {
            compiled_methods.push(function);
        } else {
            compiled_fb_bodies.push(function);
        }
    }
    // The bodies are given block by block, each block's methods then its
    // copies, but the layout numbers every block's methods before every
    // copy. The container lists a function at the index of its id
    // (REQ-CF-codegen-036), so the methods are returned in id order.
    compiled_methods.sort_by_key(|function| function.function_id.raw());
    Ok((compiled_fb_bodies, compiled_methods))
}

/// The positions in `bodies` of the bodies the backend compiles, in the
/// order it compiles them: each after every body of `bodies` it calls, and
/// otherwise in the order of `bodies`.
pub(crate) fn compile_order(lowering: &Program, bodies: &[BodyKey]) -> Vec<usize> {
    let position: HashMap<BodyKey, usize> = bodies
        .iter()
        .enumerate()
        .map(|(index, key)| (*key, index))
        .collect();
    let mut order = Vec::with_capacity(bodies.len());
    let mut visited = vec![false; bodies.len()];
    for start in 0..bodies.len() {
        visit(lowering, bodies, &position, start, &mut visited, &mut order);
    }
    order
}

/// Puts the body at `index` in `order` after each body of `bodies` it
/// calls, unless it is already visited.
fn visit(
    lowering: &Program,
    bodies: &[BodyKey],
    position: &HashMap<BodyKey, usize>,
    index: usize,
    visited: &mut [bool],
    order: &mut Vec<usize>,
) {
    if visited[index] {
        return;
    }
    visited[index] = true;
    for callee in bodies_called(lowering, bodies[index]) {
        if let Some(callee) = position.get(&callee) {
            visit(lowering, bodies, position, *callee, visited, order);
        }
    }
    order.push(index);
}

/// The bodies the body `key` calls: for a call on the instance it runs on of
/// a method another block declares, the calling block's copy of the method;
/// for any other call, the method's own body.
pub(crate) fn bodies_called(lowering: &Program, key: BodyKey) -> Vec<BodyKey> {
    let calling_block = key.copy_for.or_else(|| block_of(lowering, key.pou));
    method_calls(lowering, key.pou)
        .into_iter()
        .map(|call| {
            let declaring = lowering.pous().method_of(call.method);
            let copy_for = if call.on_own_instance && declaring != calling_block {
                calling_block
            } else {
                None
            };
            BodyKey {
                pou: call.method,
                copy_for,
            }
        })
        .collect()
}

/// The function block whose instance the body of `pou` runs on: the block's
/// own, or a method's block; `None` for any other POU.
pub(crate) fn block_of(lowering: &Program, pou: PouId) -> Option<PouId> {
    match lowering.parts(pou)?.kind {
        PouKind::FunctionBlock => Some(pou),
        PouKind::Method => lowering.pous().method_of(pou),
        PouKind::Program | PouKind::Function => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{block_of, bodies_called, compile_order, BodyKey};
    use crate::test_support::{lowered, pou_named};

    const INHERITED: &str = "
FUNCTION_BLOCK Base
  VAR n : DINT; END_VAR
  METHOD Inc n := n + 1; END_METHOD
  METHOD Twice
    THIS^.Inc();
    THIS^.Inc();
  END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Base
  METHOD Run
    THIS^.Twice();
  END_METHOD
  THIS^.Run();
END_FUNCTION_BLOCK
PROGRAM main
  VAR d : Derived; END_VAR
  d();
  d.Twice();
END_PROGRAM
";

    fn own(pou: ironplc_ir::lowered::PouId) -> BodyKey {
        BodyKey {
            pou,
            copy_for: None,
        }
    }

    #[test]
    fn bodies_called_when_call_on_own_instance_of_inherited_method_then_calling_blocks_copy() {
        let program = lowered(INHERITED);
        let derived = pou_named(&program, "Derived");

        let called = bodies_called(&program, own(pou_named(&program, "Run")));

        assert_eq!(
            vec![BodyKey {
                pou: pou_named(&program, "Twice"),
                copy_for: Some(derived),
            }],
            called
        );
    }

    #[test]
    fn bodies_called_when_copy_calls_sibling_on_own_instance_then_same_blocks_copy() {
        let program = lowered(INHERITED);
        let derived = pou_named(&program, "Derived");
        let copy = BodyKey {
            pou: pou_named(&program, "Twice"),
            copy_for: Some(derived),
        };

        let called = bodies_called(&program, copy);

        assert_eq!(
            vec![BodyKey {
                pou: pou_named(&program, "Inc"),
                copy_for: Some(derived),
            }],
            called
        );
    }

    #[test]
    fn bodies_called_when_call_on_own_instance_of_own_method_then_method() {
        let program = lowered(INHERITED);

        let called = bodies_called(&program, own(pou_named(&program, "Derived")));

        assert_eq!(vec![own(pou_named(&program, "Run"))], called);
    }

    #[test]
    fn bodies_called_when_call_on_other_instance_then_method() {
        let program = lowered(INHERITED);

        let called = bodies_called(&program, own(pou_named(&program, "main")));

        assert_eq!(vec![own(pou_named(&program, "Twice"))], called);
    }

    #[test]
    fn compile_order_when_bodies_call_later_ones_then_callees_first() {
        let program = lowered(INHERITED);
        let derived = pou_named(&program, "Derived");
        let copy = |name| BodyKey {
            pou: pou_named(&program, name),
            copy_for: Some(derived),
        };
        let bodies = [
            own(derived),
            own(pou_named(&program, "Run")),
            copy("Twice"),
            copy("Inc"),
        ];

        assert_eq!(vec![3, 2, 1, 0], compile_order(&program, &bodies));
    }

    #[test]
    fn compile_order_when_no_body_calls_another_then_given_order() {
        let program = lowered(INHERITED);
        let bodies = [
            own(pou_named(&program, "Inc")),
            own(pou_named(&program, "Base")),
        ];

        assert_eq!(vec![0, 1], compile_order(&program, &bodies));
    }

    #[test]
    fn block_of_when_method_then_its_block_and_program_then_none() {
        let program = lowered(INHERITED);

        assert_eq!(
            Some(pou_named(&program, "Base")),
            block_of(&program, pou_named(&program, "Inc"))
        );
        assert_eq!(None, block_of(&program, pou_named(&program, "main")));
    }
}
