//! Post-emission peephole optimizer for bytecode.
//!
//! Runs an ordered sequence of passes over the raw bytecode buffer produced by
//! the emitter. Each pass matches adjacent instruction pairs against one family
//! of identity/no-op patterns and removes them.
//!
//! The buffer arrives before the emitter has patched its jumps, so no pass
//! sees an encoded branch offset and none needs to adjust one. What the
//! optimizer is given instead is the set of offsets the jumps target; it
//! returns an old→new offset map, and the emitter resolves every jump
//! against the new positions afterwards.
//!
//! These passes run after the emitter's own in-line peephole optimizations
//! (consecutive load -> DUP, store-load -> DUP+STORE) and complement them by
//! handling patterns that are only visible once the full instruction stream
//! exists.
//!
//! Passes:
//!
//! 1. [`pass_self_assign`] — `LOAD_VAR x; STORE_VAR x` (same var, same type).
//! 2. [`pass_arith_identity`] — `LOAD_CONST 0; ADD|SUB` on integers,
//!    `LOAD_CONST 0.0; SUB` on floats, and `LOAD_CONST 1; MUL|DIV`
//!    (matching width). Float `ADD` is excluded: `-0.0 + 0.0` is `+0.0`.
//! 3. [`pass_const_trunc`] — `LOAD_CONST_I32; TRUNC_*`, where the truncation
//!    is resolved at compile time instead of at every scan.
//!
//! Instructions that are the target of a jump are never removed; this
//! preserves basic-block boundaries and guarantees jump targets always
//! map to a valid new offset.

mod pass_arith_identity;
mod pass_const_trunc;
mod pass_self_assign;
mod rewrite;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use ironplc_ir::FileId;
use ironplc_ir::{Diagnostic, Label};

use crate::compile::PoolConstant;
use crate::emit::UnpatchedCode;

/// Maps every old (pre-optimization) byte offset to its new offset in the
/// optimized bytecode. Includes one-past-the-end so spans that touch the end
/// of the function can still be remapped.
pub(crate) type OffsetMap = HashMap<usize, usize>;

/// Remaps an emitter line map through the optimizer's old→new offset table.
///
/// For each entry the old `bytecode_offset` is looked up in `offset_map`,
/// which by construction maps every instruction boundary — including
/// removed instructions — to the position the next surviving instruction
/// occupies in the optimized stream ("snap forward").
///
/// Two kinds of entry are dropped, both of them legitimate outcomes rather
/// than errors:
///
/// - An entry whose remapped offset lands at or past the new end of the
///   function. Every instruction it could have pointed at was removed, so
///   there is no longer an instruction to attribute the source position to
///   and nothing to record.
/// - An entry that lands on the same offset as a later one. A line map holds
///   one position per offset, and the last entry is the one kept. Two entries
///   share an offset only when every instruction between them was removed, so
///   the last is the one that describes the instruction now there. A statement
///   removed whole, such as `n := n`, loses its entry this way, and the
///   statement after it keeps its own line.
///
/// Only this optimizer's removals make entries collide. The emitter's own
/// entries never share an offset, even where its store-load peephole applies:
/// the load it elides records no entry, and the `DUP` it inserts goes before
/// the last instruction emitted, so no entry lies beyond it to be moved.
///
/// An entry whose old offset is *not in the map at all* is a different
/// matter. The map covers every instruction boundary plus one-past-the-end,
/// and the emitter only records an entry immediately before pushing an
/// opcode, so a miss means an entry sits at an offset that is not an
/// instruction start. That is a defect in the compiler, not a property of the
/// program being compiled, so it is reported as [`Problem::InternalError`]
/// rather than dropped.
///
/// [`Problem::InternalError`]: ironplc_problems::Problem::InternalError
pub(crate) fn remap_line_map(
    raw: Vec<crate::emit::EmittedLineMapEntry>,
    offset_map: &OffsetMap,
    new_bytecode_len: u16,
) -> Result<Vec<crate::emit::EmittedLineMapEntry>, Diagnostic> {
    let mut out: Vec<crate::emit::EmittedLineMapEntry> = Vec::with_capacity(raw.len());
    for entry in raw {
        let Some(&new_offset) = offset_map.get(&(entry.bytecode_offset as usize)) else {
            return Err(Diagnostic::internal_error_at(Label::file(
                FileId::default(),
                format!(
                    "line map entry at bytecode offset {} is not an instruction boundary",
                    entry.bytecode_offset
                ),
            )));
        };
        if new_offset >= new_bytecode_len as usize {
            continue;
        }
        let new_offset = new_offset as u16;
        if out.last().is_some_and(|e| e.bytecode_offset == new_offset) {
            out.pop();
        }
        out.push(crate::emit::EmittedLineMapEntry {
            bytecode_offset: new_offset,
            ..entry
        });
    }
    Ok(out)
}

/// Threads bytecode through the pass sequence, accumulating one old→new
/// offset map that covers the whole pipeline.
struct Pipeline {
    bytecode: Vec<u8>,
    /// Offsets in `bytecode` no pass may remove or rewrite — the positions
    /// the function's jumps land on. Remapped after every pass so it always
    /// describes the current bytes.
    protected: HashSet<usize>,
    /// Maps original offsets to offsets in `bytecode`. `None` until the first
    /// pass has run, after which it is that pass's own map.
    map: Option<OffsetMap>,
}

impl Pipeline {
    fn run(&mut self, pass: impl FnOnce(&[u8], &HashSet<usize>) -> (Vec<u8>, OffsetMap)) {
        let (bytecode, map) = pass(&self.bytecode, &self.protected);
        self.bytecode = bytecode;
        // A protected offset is an instruction boundary that no pass may
        // remove, so the map carries it to the boundary it now occupies.
        self.protected = self.protected.iter().map(|offset| map[offset]).collect();
        // Composition is total: every value in the accumulated map is an
        // offset this pass's input had an instruction boundary at (or its
        // length), because both are accumulated from surviving instruction
        // sizes — and those are exactly the keys `map` covers.
        self.map = Some(match self.map.take() {
            None => map,
            Some(prev) => prev
                .into_iter()
                .map(|(old, intermediate)| (old, map[&intermediate]))
                .collect(),
        });
    }
}

/// Runs the peephole optimizer on un-patched emitter output.
///
/// Returns the optimized byte vector along with an old→new offset map. The
/// offset map covers every original instruction's start offset plus the
/// one-past-the-end position, so callers can remap any span that points into
/// (or just past) the original bytecode — including the emitter's own labels
/// and pending jump patches. If no patterns are found, the output bytes equal
/// the input and the map is the identity over instruction boundaries.
pub(crate) fn optimize(
    code: UnpatchedCode<'_>,
    constants: &mut Vec<PoolConstant>,
) -> (Vec<u8>, OffsetMap) {
    if code.bytecode.is_empty() {
        // Still map the one-past-the-end position, which for empty bytecode
        // is 0: a label may be bound there even when nothing was emitted.
        return (Vec::new(), OffsetMap::from([(0, 0)]));
    }

    let mut pipeline = Pipeline {
        bytecode: code.bytecode.to_vec(),
        protected: code.jump_targets,
        map: None,
    };

    // The passes below match on disjoint opcode pairs, so this order does not
    // affect the result. It is fixed and named here so that a pass whose
    // output feeds another has one obvious place to say so — and one obvious
    // place to add a fixed-point loop, if one is ever needed. Nothing needs
    // one today.
    pipeline.run(pass_self_assign::apply);
    pipeline.run(|bytecode, protected| pass_arith_identity::apply(bytecode, protected, constants));
    // Runs last of the three: it is the only pass that appends to the constant
    // pool, so nothing after it can be reading a stale pool.
    pipeline.run(|bytecode, protected| pass_const_trunc::apply(bytecode, protected, constants));

    (
        pipeline.bytecode,
        pipeline.map.expect("at least one pass runs"),
    )
}
