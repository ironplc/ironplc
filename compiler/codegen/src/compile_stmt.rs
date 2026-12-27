//! The source position each statement of a body records for the line map,
//! and a `RETURN`. The statements themselves are compiled from the lowered
//! program ([`crate::body::emit_body`]).

use ironplc_ir::SourceSpan;

use super::compile::{CompileContext, CurrentFunctionReturn};
use super::compile_expr::emit_load_var;
use crate::emit::Emitter;

/// Records `span` as the source position of the opcodes that follow, so
/// they get a line-map entry pointing at the statement there.
///
/// Looks up the span's `FileId` in the SOURCE_FILE_TABLE registry built at
/// the start of compilation. If the file isn't registered (synthetic ASTs,
/// unknown spans) or the registry has no source bytes for it (the
/// [`crate::EmptyLookup`] case), no entry is recorded — there's no useful
/// (line, column) to surface, and a `file_id` without a position would only
/// confuse a debugger.
pub(crate) fn record_position(emitter: &mut Emitter, ctx: &CompileContext, span: &SourceSpan) {
    record_offset(emitter, ctx, span, |_| span.start);
}

/// Records the keyword that closes the statement at `span`, such as its
/// `END_CASE`, as the source position of the opcodes that follow.
///
/// What runs after a statement that encloses others can belong to no
/// statement: the return at the end of a body, or the jump over an `ELSE`.
/// Without a position of its own it is on the line emitted last, which is in
/// the last branch whether or not that branch ran. A statement that follows
/// records its own position, so nothing is recorded here for it.
pub(crate) fn record_end_position(emitter: &mut Emitter, ctx: &CompileContext, span: &SourceSpan) {
    record_offset(emitter, ctx, span, |text| {
        text.get(..span.end).map_or(span.end, |through_end| {
            through_end
                .trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_')
                .len()
        })
    });
}

/// Records the position of the byte `offset` picks in the text of the file
/// `span` is in.
fn record_offset(
    emitter: &mut Emitter,
    ctx: &CompileContext,
    span: &SourceSpan,
    offset: impl FnOnce(&str) -> usize,
) {
    let Some(file_id) = ctx.debug_source_files.get(&span.file_id) else {
        return;
    };
    let Some(bytes) = ctx.debug_source_files.source_bytes(&span.file_id) else {
        return;
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    let lc = ironplc_ir::LineColumn::from_offset(text, offset(text));
    // 0-based → 1-based; clamp to u16 range (source files larger than
    // ~64k lines are theoretical, but the saturating add keeps us out
    // of UB territory either way).
    let line = u16::try_from(lc.line.saturating_add(1)).unwrap_or(u16::MAX);
    let column = u16::try_from(lc.column.saturating_add(1)).unwrap_or(u16::MAX);
    emitter.set_source_position(
        file_id,
        ironplc_container::SourceLine::new(line),
        ironplc_container::SourceColumn::new(column),
    );
}

/// Emits a `RETURN` from the current body.
///
/// Inside a function with a return value, an early RETURN must first push
/// the current return-value variable so the caller sees a value on the stack
/// (matching the trailing load+RET emitted at the end of the function body).
pub(crate) fn emit_return(emitter: &mut Emitter, ctx: &CompileContext) {
    match ctx.current_function_return {
        Some(CurrentFunctionReturn::Scalar { var_index, op_type }) => {
            emit_load_var(emitter, var_index, op_type);
            emitter.emit_ret();
        }
        Some(CurrentFunctionReturn::String { data_offset }) => {
            emitter.emit_str_load_var(data_offset);
            emitter.emit_ret();
        }
        None => {
            emitter.emit_ret_void();
        }
    }
}
