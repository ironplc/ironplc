//! Compiles an IEC 61131-3 AST into a bytecode container.
//!
//! This module walks the AST produced by the parser/analyzer and generates
//! bytecode that the IronPLC VM can execute.
//!
//! # Supported constructs
//!
//! - PROGRAM declarations with all 8 IEC 61131-3 integer types
//!   (SINT, INT, DINT, LINT, USINT, UINT, UDINT, ULINT),
//!   2 floating-point types (REAL, LREAL),
//!   5 bit string types (BOOL, BYTE, WORD, DWORD, LWORD)
//! - Assignment statements with truncation for narrow types
//! - Integer literal constants (i32 and i64)
//! - Real literal constants (f32 and f64)
//! - Boolean literal constants (TRUE, FALSE)
//! - Bit string literal constants (BYTE, WORD, DWORD, LWORD prefixed)
//! - Binary Add, Sub, Mul, Div, Mod, and Pow operators
//! - Unary Neg and Not operators
//! - Comparison operators (=, <>, <, <=, >, >=)
//! - Boolean operators (AND, OR, XOR, NOT) with logical semantics
//! - Bitwise operators (AND, OR, XOR, NOT) for bit string types (BYTE, WORD, DWORD, LWORD)
//! - Bit shift/rotate functions (SHL, SHR, ROL, ROR) for bit string types
//! - MUX (multiplexer) function with variable arity (2..16 inputs)
//! - Variable references (named symbolic variables)
//! - IF/ELSIF/ELSE statements
//! - CASE statements (integer and subrange selectors)
//! - WHILE, FOR, and REPEAT iteration statements
//! - EXIT (break from innermost loop) and RETURN (early program exit)
//!
//! # Not yet supported
//!
//! - TODO: VAR_IN_OUT of a non-elementary type such as STRING[N] (only
//!   elementary types are passed by reference)
//! - TODO: STRING[N] in STRUCT members (parsed, but struct compilation not implemented)
//!
//! # Integer type strategy: promote-operate-truncate
//!
//! Two native operation widths: **i32** (for ≤32-bit types) and **i64**
//! (for 64-bit types). Variables are loaded/stored at native width.
//! After arithmetic at native width, narrow types (SINT, INT, USINT, UINT)
//! are truncated back to their declared range before storing.

use std::collections::{HashMap, HashSet};

use ironplc_container::debug_section::FuncNameEntry;
use ironplc_container::{
    CharWidth, Container, ContainerBuilder, FbTypeId, FunctionId, UserFbDescriptor, VarIndex,
};
// The string data-region layout lives in `ironplc-container` so the analyzer
// and codegen size strings the same way. Re-exported here because the rest of
// codegen reaches for these through `compile`.
pub(crate) use ironplc_container::string_region_size;
use ironplc_ir::lowered::{FieldIdx, PouId, Program, StandardFunctionBlock, VarId};
use ironplc_ir::SourceSpan;
use ironplc_ir::{Diagnostic, Label};

use crate::access::{Named, Stored};
use crate::emit::Emitter;
use crate::held_instances::{HeldField, HeldInstance, HeldSlot, RegionField, StringField};
use crate::instance_arrays::FbArrayInfo;
use crate::layout::names::{ScopeId, Scoped};

/// The native operation width used for arithmetic and comparisons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum OpWidth {
    /// 32-bit integer operations (for SINT, INT, DINT, USINT, UINT, UDINT).
    W32,
    /// 64-bit integer operations (for LINT, ULINT).
    W64,
    /// 32-bit float operations (for REAL).
    F32,
    /// 64-bit float operations (for LREAL).
    F64,
}

/// Whether a type uses signed or unsigned semantics for division and comparison.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Signedness {
    Signed,
    Unsigned,
}

/// Type information for a variable, used to select the correct opcodes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VarTypeInfo {
    /// The native operation width (i32 or i64).
    pub(crate) op_width: OpWidth,
    /// Whether signed or unsigned opcodes are used for division/comparison.
    pub(crate) signedness: Signedness,
    /// The declared storage width in bits (8, 16, 32, or 64).
    pub(crate) storage_bits: u8,
}

/// Shorthand for the operation type tuple used during expression compilation.
pub(crate) type OpType = (OpWidth, Signedness);

/// The default operation type: 32-bit signed (used for pure-constant expressions).
pub(crate) const DEFAULT_OP_TYPE: OpType = (OpWidth::W32, Signedness::Signed);

/// The type of a value of the default operation type, stored at its full
/// width.
pub(crate) const DEFAULT_VAR_TYPE_INFO: VarTypeInfo = VarTypeInfo {
    op_width: OpWidth::W32,
    signedness: Signedness::Signed,
    storage_bits: 32,
};

/// Maximum number of data-region slots (or array elements) that a single variable
/// may occupy. Keeps flat-index arithmetic within i32 range.
pub(crate) const MAX_DATA_REGION_SLOTS: u32 = 32768;

/// A constant in the pool: integer, float, or string.
///
/// `Str` holds Latin-1 bytes (narrow STRING); `WStr` holds UTF-16LE bytes
/// (wide WSTRING). The encoding is tagged per pool entry so the VM can verify
/// it against the destination (ADR-0034).
#[derive(Debug, PartialEq)]
pub(crate) enum PoolConstant {
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Str(Vec<u8>),
    WStr(Vec<u8>),
}

/// Metadata for a STRING/WSTRING variable allocated in the data region.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StringVarInfo {
    /// Byte offset into the data region where this string starts.
    pub(crate) data_offset: u32,
    /// Maximum number of code units this string can hold.
    pub(crate) max_length: u16,
    /// Per-code-unit byte width: `Narrow` for STRING, `Wide` for WSTRING.
    pub(crate) char_width: CharWidth,
}

/// Per-code-unit byte width for STRING (Latin-1 per ADR-0016).
pub(crate) const NARROW_CHAR_WIDTH: CharWidth = CharWidth::Narrow;
/// Per-code-unit byte width for WSTRING (UTF-16LE per ADR-0016).
pub(crate) const WIDE_CHAR_WIDTH: CharWidth = CharWidth::Wide;

/// Encode a character-string literal into bytes for the constant pool.
///
/// `char_width` selects the encoding per ADR-0016: `Narrow` for STRING
/// (Latin-1, one byte per character), `Wide` for WSTRING (UTF-16LE, two
/// bytes per code unit). The narrowing casts cannot lose information: the
/// analyzer rejects a literal whose characters do not fit its type (P4052,
/// at most U+00FF for STRING and U+FFFF for WSTRING) before codegen runs.
pub(crate) fn encode_string_literal(chars: &[char], char_width: CharWidth) -> Vec<u8> {
    match char_width {
        CharWidth::Narrow => chars.iter().map(|&ch| ch as u8).collect(),
        CharWidth::Wide => chars
            .iter()
            .flat_map(|&ch| (ch as u16).to_le_bytes())
            .collect(),
    }
}

/// Loads a string literal into a temp buffer at the given encoding width.
///
/// Encodes the literal (Latin-1 for narrow, UTF-16LE for wide), registers it as
/// a width-tagged constant-pool entry, and emits LOAD_CONST_STR (leaving
/// `buf_idx` on the stack). The caller stores that temp buffer into a
/// destination of the same width; the VM verifies the encoding match
/// (ADR-0034).
pub(crate) fn emit_string_literal_load(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
    chars: &[char],
    char_width: CharWidth,
) {
    let bytes = encode_string_literal(chars, char_width);
    let pool_index = if char_width.is_wide() {
        ctx.add_wstr_constant(bytes)
    } else {
        ctx.add_str_constant(bytes)
    };
    emitter.emit_load_const_str(pool_index);
}

/// Compiles a lowered program into a bytecode container.
///
/// Compiles the program instance the execution model runs, under the task it
/// binds it to, with the globals the model lists, into a container suitable
/// for execution by the VM. The lowered program holds only the POUs reachable
/// from a program, so no other is in the container.
///
/// Returns an error if the model asks for more than the VM supports (see
/// [`crate::execution`]), if the program holds a construct this backend
/// does not compile yet (P9999), or if the debug section would hold a name
/// too long for it (P9997, [`crate::debug_names`]).
pub fn compile(
    program: &Program,
    sources: &dyn ironplc_ir::source::SourceLookup,
) -> Result<Container, Diagnostic> {
    let runnable = crate::execution::runnable(program)?;
    crate::compile_method::reject_string_results(program)?;
    let mut container = compile_program(program, runnable.program, sources)?;

    if runnable.has_system_uptime {
        container.header.flags |= ironplc_container::FLAG_HAS_SYSTEM_UPTIME;
    }
    if runnable.has_system_time_of_day {
        container.header.flags |= ironplc_container::FLAG_HAS_SYSTEM_TIME_OF_DAY;
    }

    crate::execution::apply_task_schedule(&mut container, runnable.schedule);
    crate::execution::apply_task_name(&mut container, runnable.task_name);
    crate::debug_names::check(&container)?;

    Ok(container)
}

/// Idempotently registers the source file of the POU whose name is at
/// `span` with the debug section's SOURCE_FILE_TABLE. Called from
/// `compile_program` for the program and each function and function block.
fn register_pou_source_file(
    ctx: &mut CompileContext,
    span: &SourceSpan,
    sources: &dyn ironplc_ir::source::SourceLookup,
) {
    let file_id = &span.file_id;
    if ctx.debug_source_files.get(file_id).is_some() {
        return;
    }
    let bytes = sources.source_bytes(file_id);
    ctx.debug_source_files.register(file_id, bytes);
}

/// Pushes a function's line-map entries (already remapped through the
/// optimizer) into the container builder, paired with the function's
/// `FunctionId`.
fn add_line_map_entries(
    mut builder: ContainerBuilder,
    function_id: FunctionId,
    entries: &[crate::emit::EmittedLineMapEntry],
) -> ContainerBuilder {
    for entry in entries {
        builder = builder.add_line_map_entry(ironplc_container::LineMapEntry {
            function_id,
            bytecode_offset: entry.bytecode_offset,
            file_id: entry.file_id,
            source_line: entry.source_line,
            source_column: entry.source_column,
        });
    }
    builder
}

/// Holds the compiled bytecode and metadata for a user-defined function.
pub(crate) struct CompiledFunction {
    pub(crate) function_id: FunctionId,
    pub(crate) bytecode: Vec<u8>,
    pub(crate) max_stack_depth: u16,
    /// Most temp string buffers the body ever holds live at once; see
    /// [`FinalizedFunction::max_temp_depth`].
    pub(crate) max_temp_depth: u16,
    pub(crate) num_locals: u16,
    pub(crate) num_params: u16,
    pub(crate) name: String,
    /// Per-statement line-map entries with `bytecode_offset` already
    /// remapped through the optimizer. The codegen driver pairs each
    /// entry with this function's `FunctionId` before pushing to the
    /// container builder.
    pub(crate) line_map: Vec<crate::emit::EmittedLineMapEntry>,
}

/// Returns the index of `value` in `constants`, appending it if absent.
///
/// Free-standing rather than a `CompileContext` method because the peephole
/// optimizer interns constants while holding only the pool — it has no
/// context to reach through. `CompileContext::add_i32_constant` delegates
/// here so both paths dedupe against the same pool.
pub(crate) fn intern_i32_constant(constants: &mut Vec<PoolConstant>, value: i32) -> u16 {
    if let Some(i) = constants
        .iter()
        .position(|c| matches!(c, PoolConstant::I32(v) if *v == value))
    {
        return i as u16;
    }
    let index = constants.len() as u16;
    constants.push(PoolConstant::I32(value));
    index
}

/// Holds the finalized bytecode and stack depth for a single emitted function.
///
/// Returned by [`finalize_function`] to centralize the
/// optimize → patch jumps → `max_stack_depth()` sequence shared by every
/// code path that emits a function (init, scan, user functions, FB bodies).
/// Centralizing this makes future cross-cutting additions (e.g. source-map
/// plumbing) a one-site change.
pub(crate) struct FinalizedFunction {
    pub(crate) bytecode: Vec<u8>,
    pub(crate) max_stack_depth: u16,
    /// Most temporary string buffers this function ever holds live at one
    /// time. The VM releases a buffer when the instruction consuming it
    /// runs, so this bounds the function's own draw on the pool however
    /// many times its string operations execute.
    pub(crate) max_temp_depth: u16,
    /// Per-statement line-map entries with `bytecode_offset` already
    /// remapped through the optimizer's old→new offset table by
    /// [`remap_line_map`](crate::optimize::remap_line_map), which says
    /// which entries it drops.
    pub(crate) line_map: Vec<crate::emit::EmittedLineMapEntry>,
}

/// Finalizes an emitter into ready-to-store bytecode plus stack depth.
///
/// The optimizer runs before the emitter patches its jumps, so it works on
/// symbolic edges: it is told which offsets the jumps target and reports
/// where every instruction moved, and the emitter then resolves each jump
/// against the new positions.
pub(crate) fn finalize_function(
    emitter: &mut Emitter,
    ctx: &mut CompileContext,
) -> Result<FinalizedFunction, Diagnostic> {
    let raw_line_map = emitter.take_line_map();
    let (optimized, offset_map) =
        crate::optimize::optimize(emitter.unpatched_code()?, &mut ctx.constants);
    emitter.apply_optimized(optimized, &offset_map);
    let bytecode = emitter.bytecode()?.to_vec();
    let max_stack_depth = emitter.max_stack_depth();
    let max_temp_depth = emitter.max_temp_depth();
    let line_map =
        crate::optimize::remap_line_map(raw_line_map, &offset_map, bytecode.len() as u16)?;
    Ok(FinalizedFunction {
        bytecode,
        max_stack_depth,
        max_temp_depth,
        line_map,
    })
}

/// Compiles a PROGRAM and its user-defined functions into a container.
///
/// Always emits at least two functions:
/// - Function 0: init (load constants + store variables, called once by VM)
/// - Function 1: scan (program body, called every scan cycle)
/// - Functions 2+: user-defined functions
///
/// When no initial values exist, the init function is a single RET_VOID.
// Internal codegen helper split out from `compile()` purely for
// readability of the public function; called from exactly one site.
fn compile_program(
    program: &Program,
    main: PouId,
    sources: &dyn ironplc_ir::source::SourceLookup,
) -> Result<Container, Diagnostic> {
    let mut ctx = CompileContext::new();
    ctx.program = Some(program);
    ctx.standard_blocks = crate::compile_call::standard_blocks(program);
    let mut builder = ContainerBuilder::new();

    // Register every top-level POU's source file with the debug
    // section's SOURCE_FILE_TABLE. Each statement's `record_position`
    // call later looks up the resulting `SourceFileId` via
    // `ctx.debug_source_files.get(&span.file_id)` and pairs it with the
    // statement's (line, column) for the LineMapEntry. The
    // registration order (program first, then functions, then FB
    // bodies) determines the `file_id` numbering, which appears in
    // the on-disk container.
    // The lowered program names the POUs and their spans.
    let pou_spans = crate::layout::pous::source_spans(program, main)?;
    for span in &pou_spans {
        register_pou_source_file(&mut ctx, span, sources);
    }

    // Lay out every declaration from the lowered program before any body is
    // compiled against it; then compile the bodies of the functions, the
    // function blocks and their methods, each after every function and
    // method it calls, so that it finds each callee's stack depth
    // (`body_order.rs`).
    let layout = crate::layout::declarations::Layout::of(program, main, &ctx.standard_blocks)?;
    let bodies = layout.install(&mut ctx, &mut builder)?;
    let program_var_count = bodies.program_slots;
    // The templates of the instances that start again on every call take
    // the function ids after every POU's, and runs after the data region
    // laid out so far (`body/template.rs`).
    let last_function_id = bodies
        .functions
        .iter()
        .map(|function| function.function_id)
        .chain(bodies.blocks.iter().flat_map(|block| {
            core::iter::once(block.function_id)
                .chain(block.methods.iter().map(|method| method.function_id))
        }))
        .chain([FunctionId::INIT, FunctionId::SCAN])
        .map(|id| id.raw())
        .max()
        .unwrap_or(FunctionId::SCAN.raw());
    let first_template_id = last_function_id
        .checked_add(1)
        .ok_or_else(Diagnostic::internal_error)?;
    crate::body::plan_templates(
        &mut ctx,
        |element_type, elements| builder.add_array_descriptor(element_type, elements, 0),
        first_template_id,
    )?;
    let template_functions = crate::body::compile_template_functions(&mut ctx)?;
    let crate::body_order::CompiledBodies {
        functions: compiled_functions,
        blocks: compiled_fb_bodies,
        methods: compiled_methods,
    } = crate::body_order::compile_bodies(program, bodies.functions, bodies.blocks, &mut ctx)?;

    let total_variables = bodies.slots;

    // Emit bytecode for variable initial values into the init emitter, from
    // the lowered program.
    let mut init_emitter = Emitter::new();
    // Each template takes its state once, before anything else starts.
    for (function_id, compiled) in &template_functions {
        init_emitter.emit_call(
            *function_id,
            0,
            VarIndex::new(0),
            false,
            compiled.max_stack_depth,
        );
    }
    crate::body::emit_init(&mut init_emitter, &mut ctx)?;
    init_emitter.emit_ret_void();

    // Compile the program body into the scan emitter. Mark
    // FunctionId::SCAN as the current caller so any CALL / user FB_CALL
    // emitted from inside the body records a call-graph edge.
    let mut scan_emitter = Emitter::new();
    ctx.current_function_id = Some(FunctionId::SCAN);
    // A `VAR_TEMP` starts again at the head of every scan, from the lowered
    // program.
    if crate::body::restarts(&ctx)? {
        crate::body::emit_prologue(&mut scan_emitter, &mut ctx)?;
    }
    crate::body::emit_body(&mut scan_emitter, &mut ctx)?;
    ctx.current_function_id = None;
    scan_emitter.emit_ret_void();

    // Build the container.
    builder = builder.num_variables(total_variables.raw());

    // Configure data region for STRING variables.
    if ctx.data_region_offset > 0 {
        builder = builder.data_region_bytes(ctx.data_region_offset);
    }

    // Function 0: init, Function 1: scan
    let init = finalize_function(&mut init_emitter, &mut ctx)?;
    builder = builder.add_function(
        FunctionId::INIT,
        &init.bytecode,
        init.max_stack_depth,
        program_var_count,
        0,
    );
    builder = add_line_map_entries(builder, FunctionId::INIT, &init.line_map);

    let scan = finalize_function(&mut scan_emitter, &mut ctx)?;

    // Size the temp string buffer pool. A callee's buffers sit on top of
    // whatever its caller holds live, so the bound is the heaviest path
    // through the call graph, each function weighted by the most buffers
    // it holds live at once. The init function is not reachable from SCAN
    // (it only stores initial values), so it is bounded separately.
    let temp_depths: HashMap<FunctionId, u16> = compiled_functions
        .iter()
        .chain(compiled_fb_bodies.iter())
        .chain(compiled_methods.iter())
        .map(|c| (c.function_id, c.max_temp_depth))
        .chain(core::iter::once((FunctionId::SCAN, scan.max_temp_depth)))
        .collect();
    let num_temp_bufs = crate::call_graph::longest_path(&ctx.call_graph, FunctionId::SCAN, |f| {
        temp_depths.get(&f).copied().unwrap_or(0)
    })?
    .max(init.max_temp_depth);

    // Size the operand stack (REQ-LOW-codegen-228). The VM runs every body
    // on one shared stack, so a callee's slots sit on top of its caller's.
    // `CALL` and `METHOD_CALL` already fold the callee's depth into the
    // caller's at the call site, so a function or method weighs nothing
    // here; `FB_CALL` folds nothing in, so each block body weighs its own
    // depth. The bound is the heaviest path through the call graph, which
    // covers block calls nested to any level, including through a method.
    let block_stack_depths: HashMap<FunctionId, u16> = compiled_fb_bodies
        .iter()
        .map(|c| (c.function_id, c.max_stack_depth))
        .chain(core::iter::once((FunctionId::SCAN, scan.max_stack_depth)))
        .collect();
    let scan_stack_depth =
        crate::call_graph::longest_path(&ctx.call_graph, FunctionId::SCAN, |f| {
            block_stack_depths.get(&f).copied().unwrap_or(0)
        })?;

    if ctx.data_region_offset > 0 && num_temp_bufs > 0 {
        // Temp-buffer slots are uniform. When any wide string exists, size
        // each slot in wide bytes so an intermediate WSTRING value of up to
        // max_string_capacity code units fits (the VM allocator divides the
        // slot capacity by the value's char_width). Narrow-only programs
        // keep the original byte-identical sizing.
        let temp_char_width = if ctx.has_wide_string {
            WIDE_CHAR_WIDTH
        } else {
            NARROW_CHAR_WIDTH
        };
        builder = builder
            .num_temp_bufs(num_temp_bufs)
            .max_temp_buf_bytes(string_region_size(ctx.max_string_capacity, temp_char_width));
    }

    builder = builder.add_function(
        FunctionId::SCAN,
        &scan.bytecode,
        scan_stack_depth,
        program_var_count,
        0,
    );
    builder = add_line_map_entries(builder, FunctionId::SCAN, &scan.line_map);

    // Add user-defined function block bodies.
    for compiled in &compiled_fb_bodies {
        builder = builder.add_function(
            compiled.function_id,
            &compiled.bytecode,
            compiled.max_stack_depth,
            compiled.num_locals,
            compiled.num_params,
        );
        builder = add_line_map_entries(builder, compiled.function_id, &compiled.line_map);
    }

    // Add user FB type descriptors to the container, by type id: the map
    // iterates in an order that differs between runs, and the same source
    // must compile to the same bytes.
    let mut user_fb_types: Vec<&UserFbTypeInfo> = ctx.user_fb_types.values().collect();
    user_fb_types.sort_by_key(|fb_info| fb_info.type_id.raw());
    for fb_info in user_fb_types {
        builder = builder.add_user_fb_type(UserFbDescriptor {
            type_id: fb_info.type_id,
            function_id: fb_info.function_id,
            var_offset: fb_info.var_offset,
            // At most `MAX_USER_FB_FIELDS`, checked when the block's
            // fields were laid out.
            num_fields: fb_info.num_fields as u8,
        });
    }

    // Add user-defined functions.
    for compiled in &compiled_functions {
        builder = builder.add_function(
            compiled.function_id,
            &compiled.bytecode,
            compiled.max_stack_depth,
            compiled.num_locals,
            compiled.num_params,
        );
        builder = add_line_map_entries(builder, compiled.function_id, &compiled.line_map);
    }

    // Add METHOD bodies (OOP extension, ADR-0041 Phase 1). Function IDs
    // are positional in the container, so these must be added last --
    // registration assigned them `2 + fb_decls.len() + func_decls.len()..`,
    // continuing directly after the user functions just added above.
    for compiled in &compiled_methods {
        builder = builder.add_function(
            compiled.function_id,
            &compiled.bytecode,
            compiled.max_stack_depth,
            compiled.num_locals,
            compiled.num_params,
        );
        builder = add_line_map_entries(builder, compiled.function_id, &compiled.line_map);
    }

    // Add the functions of the templates, whose ids follow the methods'.
    for (function_id, compiled) in &template_functions {
        builder = builder.add_function(
            *function_id,
            &compiled.bytecode,
            compiled.max_stack_depth,
            0,
            0,
        );
    }

    // Every body is compiled, so every reference the program makes has
    // listed the variable it names. The VM checks each access through a
    // reference against this table.
    builder = builder.object_table(std::mem::take(&mut ctx.objects).into_table());

    // Add the SOURCE_FILE_TABLE (tag 6). `ctx.debug_source_files`
    // accumulated one entry per POU source file; insertion order is
    // the file's SourceFileId, which the line-map entries above
    // already reference.
    let source_file_entries = std::mem::take(&mut ctx.debug_source_files).into_entries();
    if !source_file_entries.is_empty() {
        builder = builder.add_source_files(source_file_entries);
    }

    // Compute the worst-case PLC call depth from the static call graph
    // and stamp it on the header so `VmReady::start` can reject
    // containers that wouldn't fit in the embedder's frame buffer
    // (Trap::ProgramExceedsCallDepth). Cycles should already be
    // rejected by semantic analysis (Problem::RecursiveCycle); the DFS
    // is a defensive backstop that surfaces an internal error.
    let mut max_call_depth =
        crate::call_graph::compute_max_call_depth(&ctx.call_graph, FunctionId::SCAN)?;
    // `init` calls the function of each template, one frame deep.
    if !template_functions.is_empty() {
        max_call_depth = max_call_depth.max(2);
    }

    builder = builder
        .init_function_id(FunctionId::INIT)
        .entry_function_id(FunctionId::SCAN)
        .shared_globals_size(program_var_count)
        .max_call_depth(max_call_depth);

    // Add debug info, named as the lowered program names each POU.
    let program_name = crate::body::pou_name(&ctx, ctx.scope)?;
    builder = builder
        .add_func_name(FuncNameEntry {
            function_id: FunctionId::INIT,
            name: format!("{program_name}_init"),
        })
        .add_func_name(FuncNameEntry {
            function_id: FunctionId::SCAN,
            name: program_name,
        });

    for compiled in &compiled_fb_bodies {
        builder = builder.add_func_name(FuncNameEntry {
            function_id: compiled.function_id,
            name: compiled.name.clone(),
        });
    }
    for compiled in &compiled_functions {
        builder = builder.add_func_name(FuncNameEntry {
            function_id: compiled.function_id,
            name: compiled.name.clone(),
        });
    }
    for compiled in &compiled_methods {
        builder = builder.add_func_name(FuncNameEntry {
            function_id: compiled.function_id,
            name: compiled.name.clone(),
        });
    }

    // Add constants to the pool.
    //
    // This must come after every `finalize_function` call, not merely after
    // the last `compile_*` one: the peephole optimizer interns constants of
    // its own (folding `LOAD_CONST_I32; TRUNC_*` to an already-truncated
    // value), so the pool is still growing until the final function has been
    // finalized. Emitting it earlier leaves those loads pointing past the end
    // of the emitted pool, which the VM rejects as `InvalidConstantIndex`.
    for constant in &ctx.constants {
        match constant {
            PoolConstant::I32(v) => builder = builder.add_i32_constant(*v),
            PoolConstant::I64(v) => builder = builder.add_i64_constant(*v),
            PoolConstant::F32(v) => builder = builder.add_f32_constant(*v),
            PoolConstant::F64(v) => builder = builder.add_f64_constant(*v),
            PoolConstant::Str(v) => builder = builder.add_str_constant(v),
            PoolConstant::WStr(v) => builder = builder.add_wstr_constant(v),
        }
    }

    let container = builder.build();

    // The verifier finds each function by its id, so the directory is
    // checked before it (REQ-CF-codegen-036).
    crate::function_directory::verify_function_directory(&container)?;

    // Verify operand-stack discipline before the container escapes codegen.
    // See `crate::stack_balance` for why this is a hard error and
    // `specs/design/bytecode-verifier-rules.md` for the rules it enforces.
    crate::stack_balance::verify_container(&container)?;

    Ok(container)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StringParamInfo {
    /// Byte offset in the data region where this parameter's string is stored.
    pub(crate) data_offset: u32,
    /// Maximum number of code units this parameter can hold.
    pub(crate) max_length: u16,
    /// Per-code-unit byte width: `Narrow` for STRING, `Wide` for WSTRING.
    pub(crate) char_width: CharWidth,
}

/// How a call site passes an argument to one input parameter
/// (`VAR_INPUT`/`VAR_IN_OUT`) of a user-defined function or method.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ParamPassing {
    /// The argument's value is pushed onto the operand stack at its own
    /// type, which the analyzer converted to the parameter's (ADR-0056), and
    /// `CALL` stores it in the parameter's slot.
    Value,
    /// The argument is copied into the parameter's data region space before
    /// `CALL` or `METHOD_CALL`, and a dummy value is pushed for the slot the
    /// call pops.
    String(StringParamInfo),
    /// A `VAR_IN_OUT` argument: the variable's reference (its
    /// variable-table index) is pushed, and the function reads and writes
    /// the caller's variable through it.
    Reference,
}

/// Metadata for a STRING/WSTRING return value in a user-defined function.
///
/// When a function returns STRING/WSTRING, the return value lives in the
/// data region rather than on the operand stack.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StringReturnInfo {
    /// Byte offset in the data region where the return string is stored.
    pub(crate) data_offset: u32,
    /// Maximum number of code units the return string can hold.
    pub(crate) max_length: u16,
    /// Per-code-unit byte width: `Narrow` for STRING, `Wide` for WSTRING.
    pub(crate) char_width: CharWidth,
}

/// Metadata for a compiled user-defined function.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UserFunctionInfo {
    /// The function ID assigned in the container.
    pub(crate) function_id: FunctionId,
    /// The absolute variable table offset where this function's parameters start.
    pub(crate) var_offset: VarIndex,
    /// Number of input parameters.
    pub(crate) num_params: u16,
    /// How the call site passes each input parameter, in declaration order.
    pub(crate) params: Vec<ParamPassing>,
    /// If the function returns STRING/WSTRING, info about the return string
    /// in the data region. Used at call sites to initialize the return string
    /// header before CALL.
    pub(crate) return_string_info: Option<StringReturnInfo>,
    /// If the function returns a structure, the array descriptor index of its
    /// return variable's data region. A call site assigning the result to a
    /// whole variable (`s := f()`) needs it to emit `COPY_REGION`, whose
    /// source size comes from the descriptor rather than an operand.
    pub(crate) return_struct_desc_index: Option<u16>,
    /// Whether the function returns a value: `false` for a function
    /// declared without a return type, whose `CALL` leaves nothing.
    pub(crate) has_return_value: bool,
    /// The slot of each `VAR_OUTPUT`, by its lowered variable, which a call
    /// reads its outputs from after the function returns.
    pub(crate) outputs: HashMap<VarId, VarIndex>,
    /// Where in the data region each `STRING` or `WSTRING` `VAR_OUTPUT`
    /// is, by its lowered variable, which a call reads it from after the
    /// function returns.
    pub(crate) string_outputs: HashMap<VarId, StringVarInfo>,
}

/// Tracks state during compilation of a single program.
/// Metadata for a function block instance variable.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FbInstanceInfo {
    /// Variable table index holding the data region offset.
    pub(crate) var_index: VarIndex,
    /// Type ID for FB_CALL dispatch.
    pub(crate) type_id: FbTypeId,
    /// Data region byte offset where this instance's fields start.
    pub(crate) data_offset: u32,
    /// How many slots its fields and those of the instances they hold take,
    /// one after another from `data_offset` on.
    pub(crate) slots: u32,
    /// How many bytes its run of the data region takes: its fields, then the
    /// runs of the instances, strings, structures and arrays they hold.
    pub(crate) bytes: u32,
    /// The index of each field of its block's lowered type that it keeps.
    pub(crate) field_indices: HashMap<FieldIdx, FbFieldIndex>,
    /// The declared type of each field of its block's lowered type that it
    /// keeps: the operation type a value stored in the field or read from
    /// it is compiled at, and the width a store narrows it to.
    pub(crate) field_types: HashMap<FieldIdx, VarTypeInfo>,
    /// The instances, structures and arrays its fields hold, and theirs,
    /// whose offsets the setup block stores in the fields that hold them
    /// (`held_instances.rs`).
    pub(crate) held: Vec<HeldInstance>,
}

/// The index of a field of a function block instance, one slot each, which
/// `FB_LOAD_PARAM` and `FB_STORE_PARAM` name by a byte.
pub(crate) type FbFieldIndex = u8;

/// The type ID of the first user-defined function block; each next one, in
/// library order, takes the next.
pub(crate) const FIRST_USER_FB_TYPE_ID: FbTypeId = FbTypeId::new(0x1000);

/// Metadata for a compiled user-defined function block type.
#[derive(Debug, PartialEq)]
pub(crate) struct UserFbTypeInfo {
    /// Unique type ID for FB_CALL dispatch (starts at 0x1000).
    pub(crate) type_id: FbTypeId,
    /// Number of data-region fields in each instance.
    pub(crate) num_fields: usize,
    /// The index of each field of the block's lowered type, its ordinal
    /// position among the copy slots.
    pub(crate) field_indices: HashMap<FieldIdx, FbFieldIndex>,
    /// Function ID of the compiled FB body in the container.
    pub(crate) function_id: FunctionId,
    /// Variable table offset where the FB body's slots start.
    pub(crate) var_offset: u16,
    /// The declared type of each field of the block's lowered type, as
    /// [`FbInstanceInfo::field_types`].
    pub(crate) field_types: HashMap<FieldIdx, VarTypeInfo>,
    /// The fields that hold an instance of a block (`held_instances.rs`).
    pub(crate) held_fields: Vec<HeldField>,
    /// The fields that hold a structure or an array in a run of the data
    /// region of their own (`held_instances.rs`).
    pub(crate) region_fields: Vec<RegionField>,
    /// The fields that hold an array of function block instances
    /// (`instance_arrays.rs`).
    pub(crate) array_fields: Vec<FbFieldIndex>,
    /// What a call of each of the block's methods needs, by the method's
    /// lowered POU (OOP extension, ADR-0041 Phase 1).
    pub(crate) methods: HashMap<PouId, UserMethodInfo>,
}

/// Compilation metadata for a single `METHOD` declared on a user-defined
/// function block type (OOP extension, ADR-0041 Phase 1: static
/// dispatch). A method shares its owning type's field scratch region
/// (`UserFbTypeInfo::var_offset`/`num_fields`) for `self` access, and has
/// its own additional, non-shared param/local scratch region allocated
/// immediately after -- see `compile_method::compile_user_method`.
#[derive(Debug, PartialEq)]
pub(crate) struct UserMethodInfo {
    /// Function ID of the compiled method body in the container.
    pub(crate) function_id: FunctionId,
    /// Variable table offset where this method's own param/local slots
    /// start (immediately after the owning type's field region, or after
    /// a previously laid out sibling method's own region). `0` until the
    /// block is laid out.
    pub(crate) param_var_off: u16,
    /// Number of VAR_INPUT/VAR_IN_OUT parameters, in declaration order.
    pub(crate) num_params: u16,
    /// How a call passes each VAR_INPUT and VAR_IN_OUT parameter, in
    /// declaration order: the order a call's normal form names them in.
    pub(crate) params: Vec<ParamPassing>,
    pub(crate) has_return_value: bool,
    /// The slot of each `VAR_OUTPUT`, by its lowered variable, which a call
    /// reads its outputs from after the method returns.
    pub(crate) outputs: HashMap<VarId, VarIndex>,
    /// Where in the data region each `STRING` or `WSTRING` `VAR_OUTPUT`
    /// is, by its lowered variable, which a call reads it from after the
    /// method returns.
    pub(crate) string_outputs: HashMap<VarId, StringVarInfo>,
}

pub(crate) struct CompileContext<'p> {
    /// The lowered program every body is compiled from; `None` only for a
    /// context made to test what does not read it.
    pub(crate) program: Option<&'p Program>,
    /// The scope whose body is being compiled: the lowered POU's, which is
    /// the program's outside the other bodies once the layout is installed
    /// ([`crate::layout::names`]).
    pub(crate) scope: ScopeId,
    /// The variable-table slot of each variable.
    pub(crate) variables: Scoped<VarIndex>,
    /// The type each variable is operated and stored at.
    pub(crate) var_types: Scoped<VarTypeInfo>,
    /// Ordered list of constants added to the constant pool.
    pub(crate) constants: Vec<PoolConstant>,
    /// Where in the data region each STRING variable is.
    pub(crate) string_vars: Scoped<StringVarInfo>,
    /// The layout of each FB instance variable.
    pub(crate) fb_instances: Scoped<FbInstanceInfo>,
    /// The layout of each array of FB instances (`instance_arrays.rs`).
    pub(crate) fb_arrays: Scoped<FbArrayInfo>,
    /// The copy slot of each field of a user-defined function block that
    /// holds an instance (`held_instances.rs`).
    pub(crate) held_slots: Scoped<HeldSlot>,
    /// The copy slot of each string field of a user-defined function block,
    /// which holds the offset of the instance's run for it
    /// (`held_instances.rs`).
    pub(crate) string_fields: Scoped<StringField>,
    /// The layout of each array variable.
    pub(crate) array_vars: Scoped<crate::compile_array::ArrayVarInfo>,
    /// The layout of each structure variable.
    pub(crate) struct_vars: Scoped<crate::compile_struct::StructVarInfo>,
    /// The layout of each top-level `ARRAY OF <struct>` variable. Kept apart
    /// from `array_vars`, whose elements occupy a single slot each.
    pub(crate) struct_array_vars: Scoped<crate::compile_array_struct::StructArrayVarInfo>,
    /// How the strings each reference variable whose target is a string,
    /// or an array of strings, refers to are reached through it.
    pub(crate) string_refs: Scoped<crate::compile_reference::StringRefInfo>,
    /// The descriptor that sizes the whole array or structure each
    /// reference variable whose target is an array or a structure refers to.
    pub(crate) region_refs: Scoped<u16>,
    /// Where the run that a string, structure or array field of a function
    /// block holds starts in each instance.
    pub(crate) field_runs: crate::layout::FieldRuns,
    /// The variables a reference can name, which the object table lists.
    pub(crate) objects: crate::objects::Objects,
    /// Next available byte offset in the data region.
    pub(crate) data_region_offset: u32,
    /// The templates of the initial state of the instances that start again
    /// on every call, and the instances that start from each
    /// (`body/template.rs`).
    pub(crate) templates: crate::body::Templates<'p>,
    /// Maximum string capacity across all STRING variables (for temp buffer sizing).
    pub(crate) max_string_capacity: u16,
    /// True when any WSTRING (wide) string is declared. Temp buffers are then
    /// sized in wide bytes so an intermediate wide value fits (ADR-0035).
    pub(crate) has_wide_string: bool,
    /// Debug info: registry mapping each referenced source `FileId` to its
    /// `SourceFileId` (debug section SOURCE_FILE_TABLE index) plus cached
    /// source bytes for (line, column) conversion in `record_position`.
    pub(crate) debug_source_files: crate::source_lookup::SourceFileRegistry,
    /// What a call of each user-defined function needs, by its lowered POU.
    pub(crate) user_functions: HashMap<PouId, UserFunctionInfo>,
    /// The most a call of each user function or method adds to its
    /// caller's stack: the deepest its body's stack goes, known once the
    /// body is compiled.
    pub(crate) function_stack_depths: HashMap<FunctionId, u16>,
    /// What a call of each user-defined function block and its methods
    /// needs, by the block's lowered POU.
    pub(crate) user_fb_types: HashMap<PouId, UserFbTypeInfo>,
    /// The standard function block each lowered POU without a declaration
    /// of its own is.
    pub(crate) standard_blocks: HashMap<PouId, StandardFunctionBlock>,
    /// When compiling a function body that returns a value, describes how an
    /// early `RETURN` statement should produce the return value before the
    /// `RET` opcode. `None` for programs and FBs (RETURN emits `RET_VOID`).
    pub(crate) current_function_return: Option<CurrentFunctionReturn>,
    /// The copy of an inherited method whose body is being compiled, which
    /// keeps what the body names where its relocation says; `None` for any
    /// other body (REQ-LOW-codegen-222).
    pub(crate) copy: Option<crate::layout::MethodCopy>,
    /// Function whose body is currently being emitted; `None` outside any
    /// body. Set by the body-compilation entry points (SCAN, user
    /// functions, user-FB bodies) so [`record_call_edge`] knows who the
    /// caller is. Edges are aggregated into [`call_graph`] for the
    /// post-emission `max_call_depth` computation.
    ///
    /// [`record_call_edge`]: CompileContext::record_call_edge
    /// [`call_graph`]: CompileContext::call_graph
    pub(crate) current_function_id: Option<FunctionId>,
    /// Adjacency map: caller `FunctionId` → set of callees. Populated by
    /// [`record_call_edge`] from inside `compile_call.rs` (user CALL)
    /// and `compile_stmt.rs` (user `FB_CALL`). Empty for intrinsic
    /// FBs, which have no PLC body.
    ///
    /// [`record_call_edge`]: CompileContext::record_call_edge
    pub(crate) call_graph: HashMap<FunctionId, HashSet<FunctionId>>,
    /// The `VAR_IN_OUT` parameters of each function. Each one's slot holds
    /// a reference to the caller's variable (a variable-table index, as
    /// `REF_TO` stores) rather than a value, so it is reached through
    /// [`in_out_ref_slot`], never [`var_index`].
    ///
    /// [`in_out_ref_slot`]: CompileContext::in_out_ref_slot
    /// [`var_index`]: CompileContext::var_index
    pub(crate) in_out_params: Scoped<()>,
    /// The slot of each scope that a copy into the structure or array a
    /// field of a function block instance holds takes the field's data
    /// offset in, since `COPY_REGION` names its destination by a slot. The
    /// layout gives every scope one when a reachable block has such a field
    /// (`held_instances.rs`), and none otherwise.
    pub(crate) region_scratch: HashMap<ScopeId, VarIndex>,
}

/// Describes how a `RETURN` statement should yield the function's value.
#[derive(Clone, Copy)]
pub(crate) enum CurrentFunctionReturn {
    /// Scalar return: load the variable, then emit `RET`.
    Scalar {
        var_index: VarIndex,
        op_type: OpType,
    },
    /// STRING/WSTRING return: load the string from the data region into a
    /// temp buffer, then emit `RET`.
    String { data_offset: u32 },
}

impl<'p> CompileContext<'p> {
    pub(crate) fn new() -> Self {
        CompileContext {
            program: None,
            scope: ScopeId::Global,
            variables: Scoped::default(),
            var_types: Scoped::default(),
            constants: Vec::new(),
            string_vars: Scoped::default(),
            fb_instances: Scoped::default(),
            fb_arrays: Scoped::default(),
            held_slots: Scoped::default(),
            string_fields: Scoped::default(),
            array_vars: Scoped::default(),
            struct_vars: Scoped::default(),
            struct_array_vars: Scoped::default(),
            string_refs: Scoped::default(),
            region_refs: Scoped::default(),
            field_runs: HashMap::new(),
            objects: crate::objects::Objects::default(),
            in_out_params: Scoped::default(),
            region_scratch: HashMap::new(),
            data_region_offset: 0,
            templates: crate::body::Templates::default(),
            max_string_capacity: 0,
            has_wide_string: false,
            debug_source_files: crate::source_lookup::SourceFileRegistry::new(),
            user_functions: HashMap::new(),
            function_stack_depths: HashMap::new(),
            user_fb_types: HashMap::new(),
            standard_blocks: HashMap::new(),
            current_function_return: None,
            copy: None,
            current_function_id: None,
            call_graph: HashMap::new(),
        }
    }

    /// Records a static call-graph edge from the function whose body is
    /// currently being emitted to `callee`.
    ///
    /// No-op when no body is being emitted (e.g. during INIT, which
    /// only stores constants and never CALLs) — `current_function_id`
    /// is `None` outside body-compilation entry points.
    pub(crate) fn record_call_edge(&mut self, callee: FunctionId) {
        if let Some(caller) = self.current_function_id {
            self.call_graph.entry(caller).or_default().insert(callee);
        }
    }

    /// The lowered program every body is compiled from. It outlives the
    /// borrow of `self`, so a caller reads it while it changes the context.
    pub(crate) fn lowering(&self) -> Result<&'p Program, Diagnostic> {
        self.program.ok_or_else(Diagnostic::internal_error)
    }

    /// Looks up a variable index by identifier, using the provided span for error reporting.
    ///
    /// A `VAR_IN_OUT` parameter's slot holds a reference, not the value, so
    /// loading or storing it directly would be wrong. Sites that handle one
    /// ask [`Self::in_out_ref_slot`] first; every other site reaches here
    /// and is refused.
    ///
    /// A name with no slot is not an undeclared variable: analysis reports
    /// that first (`rule_use_declared_symbolic_var`, P4007). It is one
    /// analysis accepts and codegen does not yet give storage to, such as a
    /// variable inherited through `EXTENDS` or a `RESOURCE`'s `VAR_GLOBAL`, so
    /// it is reported as not implemented rather than as a mistake in the
    /// program.
    pub(crate) fn var_index(&self, name: &Named) -> Result<VarIndex, Diagnostic> {
        if self.is_in_out(name) {
            return Err(Diagnostic::not_implemented(Label::span(
                name.span(),
                "VAR_IN_OUT parameter used where only a local or global variable is supported",
            )));
        }
        self.slot(name).ok_or_else(|| {
            Diagnostic::not_implemented(Label::span(
                name.span(),
                "Variable that code generation does not yet give storage to",
            ))
            .with_context("variable", &name.to_string())
        })
    }

    /// The slot of the scope being compiled that a copy into the structure or
    /// array a field of a function block instance holds takes the field's
    /// data offset in, when the layout gives it one. A copy of an inherited
    /// method has its own: its scope is the method's, whose slot is out of
    /// the copy's reach (REQ-LOW-codegen-222).
    pub(crate) fn region_scratch(&self) -> Option<VarIndex> {
        match &self.copy {
            Some(copy) => copy.relocation.region_scratch,
            None => self.region_scratch.get(&self.scope).copied(),
        }
    }

    /// Returns the slot holding the reference when `name` is a `VAR_IN_OUT`
    /// parameter of the function being compiled, or `None` for any other
    /// variable.
    pub(crate) fn in_out_ref_slot(&self, name: &Named) -> Option<VarIndex> {
        if !self.is_in_out(name) {
            return None;
        }
        self.slot(name)
    }

    /// What the layout keeps `name` under for the body being compiled:
    /// `name` itself, but in a copy of an inherited method, where the body
    /// names a field of the method's block, the same field of the block the
    /// copy runs for. The layout keeps what that block's field holds in
    /// slots of that block's run, the only ones the VM lets the copy reach
    /// (REQ-LOW-codegen-222).
    ///
    /// Every lookup of what the layout keeps for a name goes through here.
    /// One that does not answers for the method's block in a copy, with a
    /// slot outside the copy's reach, which stops the program with V9005.
    fn key(&self, name: &Named) -> Stored {
        let relocated = self
            .copy
            .as_ref()
            .and_then(|copy| copy.relocation.fields.get(&name.stored));
        relocated.copied().unwrap_or(name.stored)
    }

    /// The slot of the variable `name`.
    fn slot(&self, name: &Named) -> Option<VarIndex> {
        let relocated = self
            .copy
            .as_ref()
            .and_then(|copy| copy.relocation.slots.get(&name.stored));
        relocated
            .or_else(|| self.variables.get(&self.key(name)))
            .copied()
    }

    /// Whether `name` has a slot in the variable table, a `VAR_IN_OUT`'s
    /// included.
    pub(crate) fn has_slot(&self, name: &Named) -> bool {
        self.slot(name).is_some()
    }

    /// Whether the layout gives `stored` a slot in the variable table.
    pub(crate) fn stores(&self, stored: &Stored) -> bool {
        self.variables.get(stored).is_some()
    }

    /// Whether `name` is a `VAR_IN_OUT` of the body being compiled.
    pub(crate) fn is_in_out(&self, name: &Named) -> bool {
        self.in_out_params.get(&self.key(name)).is_some()
    }

    /// Where the string variable `name` is held; `None` when it is no string.
    pub(crate) fn string_var(&self, name: &Named) -> Option<&StringVarInfo> {
        let relocated = self
            .copy
            .as_ref()
            .and_then(|copy| copy.relocation.strings.get(&name.stored));
        relocated.or_else(|| self.string_vars.get(&self.key(name)))
    }

    /// How the strings the reference variable `name` refers to are reached
    /// through it; `None` when it refers to no string or array of strings.
    pub(crate) fn string_ref(
        &self,
        name: &Named,
    ) -> Option<&crate::compile_reference::StringRefInfo> {
        self.string_refs.get(&self.key(name))
    }

    /// The descriptor that sizes the whole array or structure the reference
    /// variable `name` refers to; `None` when it refers to no such target.
    pub(crate) fn region_ref(&self, name: &Named) -> Option<u16> {
        self.region_refs.get(&self.key(name)).copied()
    }

    /// The layout of the array variable `name`; `None` when it is no array.
    pub(crate) fn array_var(&self, name: &Named) -> Option<&crate::compile_array::ArrayVarInfo> {
        self.array_vars.get(&self.key(name))
    }

    /// The layout of the structure variable `name`; `None` when it is no
    /// structure.
    pub(crate) fn struct_var(&self, name: &Named) -> Option<&crate::compile_struct::StructVarInfo> {
        self.struct_vars.get(&self.key(name))
    }

    /// The layout of the variable `name`, an array of structures; `None`
    /// when it is no such array.
    pub(crate) fn struct_array_var(
        &self,
        name: &Named,
    ) -> Option<&crate::compile_array_struct::StructArrayVarInfo> {
        self.struct_array_vars.get(&self.key(name))
    }

    /// The layout of the function block instance `name`; `None` when it is
    /// no instance.
    pub(crate) fn fb_instance(&self, name: &Named) -> Option<&FbInstanceInfo> {
        self.fb_instances.get(&self.key(name))
    }

    /// The layout of the array of function block instances `name`; `None`
    /// when it is no such array.
    pub(crate) fn fb_array(&self, name: &Named) -> Option<&FbArrayInfo> {
        self.fb_arrays.get(&self.key(name))
    }

    /// The copy slot through which the body being compiled reaches the
    /// instance the field `name` of its block holds; `None` when it is no
    /// such field.
    pub(crate) fn held_slot(&self, name: &Named) -> Option<&HeldSlot> {
        self.held_slots.get(&self.key(name))
    }

    /// How the body being compiled reaches the string the field `name` of
    /// its block holds; `None` when it is no such field.
    pub(crate) fn string_field(&self, name: &Named) -> Option<&StringField> {
        self.string_fields.get(&self.key(name))
    }

    /// The user-defined function `pou`.
    pub(crate) fn user_function(&self, pou: PouId) -> Option<&UserFunctionInfo> {
        self.user_functions.get(&pou)
    }

    /// The most a call at `span` of the user function or method
    /// `function_id` adds to its caller's stack. A function's body is
    /// compiled before the body of any POU that calls it, since the library
    /// lists a function before its callers, and a method is called only from
    /// the program's body, which is compiled last.
    pub(crate) fn function_stack_depth(
        &self,
        function_id: FunctionId,
        span: &SourceSpan,
    ) -> Result<u16, Diagnostic> {
        self.function_stack_depths
            .get(&function_id)
            .copied()
            .ok_or_else(|| {
                Diagnostic::internal_error_at(Label::span(
                    span.clone(),
                    "Function was called before its body was compiled",
                ))
            })
    }

    /// The user-defined function block `pou`.
    pub(crate) fn user_fb_type(&self, pou: PouId) -> Option<&UserFbTypeInfo> {
        self.user_fb_types.get(&pou)
    }

    /// Looks up type information for a variable by identifier.
    pub(crate) fn var_type_info(&self, name: &Named) -> Option<VarTypeInfo> {
        self.var_types.get(&self.key(name)).copied()
    }

    /// Returns the index of an existing constant matching `matches`, or
    /// pushes `new_value` and returns its index.
    fn intern_constant(
        &mut self,
        matches: impl FnMut(&PoolConstant) -> bool,
        new_value: PoolConstant,
    ) -> u16 {
        if let Some(i) = self.constants.iter().position(matches) {
            return i as u16;
        }
        let index = self.constants.len() as u16;
        self.constants.push(new_value);
        index
    }

    /// Adds an i32 constant to the pool and returns its index.
    pub(crate) fn add_i32_constant(&mut self, value: i32) -> u16 {
        intern_i32_constant(&mut self.constants, value)
    }

    /// Adds an f32 constant to the pool and returns its index.
    ///
    /// Equality uses `to_bits()` so that distinct NaN bit patterns are not
    /// collapsed to the same pool entry.
    pub(crate) fn add_f32_constant(&mut self, value: f32) -> u16 {
        self.intern_constant(
            |c| matches!(c, PoolConstant::F32(v) if v.to_bits() == value.to_bits()),
            PoolConstant::F32(value),
        )
    }

    /// Adds an f64 constant to the pool and returns its index.
    ///
    /// Equality uses `to_bits()` so that distinct NaN bit patterns are not
    /// collapsed to the same pool entry.
    pub(crate) fn add_f64_constant(&mut self, value: f64) -> u16 {
        self.intern_constant(
            |c| matches!(c, PoolConstant::F64(v) if v.to_bits() == value.to_bits()),
            PoolConstant::F64(value),
        )
    }

    /// Adds an i64 constant to the pool and returns its index.
    pub(crate) fn add_i64_constant(&mut self, value: i64) -> u16 {
        self.intern_constant(
            |c| matches!(c, PoolConstant::I64(v) if *v == value),
            PoolConstant::I64(value),
        )
    }

    /// Adds a string constant (raw bytes) to the pool and returns its index.
    pub(crate) fn add_str_constant(&mut self, value: Vec<u8>) -> u16 {
        if let Some(i) = self
            .constants
            .iter()
            .position(|c| matches!(c, PoolConstant::Str(v) if v == &value))
        {
            return i as u16;
        }
        let index = self.constants.len() as u16;
        self.constants.push(PoolConstant::Str(value));
        index
    }

    /// Adds a wide (UTF-16LE / WSTRING) string constant, deduplicating against
    /// existing wide entries. Kept distinct from [`Self::add_str_constant`] so
    /// the pool entry carries the wide encoding tag the VM verifies.
    pub(crate) fn add_wstr_constant(&mut self, value: Vec<u8>) -> u16 {
        if let Some(i) = self
            .constants
            .iter()
            .position(|c| matches!(c, PoolConstant::WStr(v) if v == &value))
        {
            return i as u16;
        }
        let index = self.constants.len() as u16;
        self.constants.push(PoolConstant::WStr(value));
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_dsl::common::Library;
    use ironplc_ir::FileId;
    use ironplc_parser::options::CompilerOptions;
    use ironplc_parser::parse_program;

    use ironplc_analyzer::SemanticContext;

    /// Helper to parse and analyze an IEC 61131-3 program string into a Library.
    ///
    /// Runs the analyzer's type resolution pass so that `Expr.expr_type` is
    /// populated, which codegen requires for control flow and bitwise operations.
    fn parse(source: &str) -> (Library, SemanticContext) {
        let library =
            parse_program(source, &FileId::default(), &CompilerOptions::default()).unwrap();
        let (analyzed, ctx) =
            ironplc_analyzer::stages::analyze(&[&library], &CompilerOptions::default()).unwrap();
        (analyzed, ctx)
    }

    #[test]
    fn encode_string_literal_when_narrow_then_one_byte_per_char() {
        let bytes = encode_string_literal(&['h', 'i'], NARROW_CHAR_WIDTH);
        assert_eq!(bytes, vec![b'h', b'i']);
    }

    #[test]
    fn encode_string_literal_when_wide_then_utf16le_two_bytes_per_char() {
        let bytes = encode_string_literal(&['h', 'i'], WIDE_CHAR_WIDTH);
        assert_eq!(bytes, vec![0x68, 0x00, 0x69, 0x00]);
    }

    #[test]
    fn encode_string_literal_when_wide_and_bmp_above_ascii_then_utf16le() {
        // U+00E9 LATIN SMALL LETTER E WITH ACUTE
        let bytes = encode_string_literal(&['é'], WIDE_CHAR_WIDTH);
        assert_eq!(bytes, vec![0xE9, 0x00]);
    }

    #[test]
    fn encode_string_literal_when_empty_then_returns_empty() {
        assert!(encode_string_literal(&[], NARROW_CHAR_WIDTH).is_empty());
        assert!(encode_string_literal(&[], WIDE_CHAR_WIDTH).is_empty());
    }

    #[test]
    fn compile_when_simple_assignment_then_produces_container() {
        let source = "
PROGRAM main
  VAR
    x : DINT;
  END_VAR
  x := 10;
END_PROGRAM
";
        let (library, context) = parse(source);
        let container = crate::test_support::compile_analyzed(&library, &context).unwrap();

        assert_eq!(container.header.num_variables, 1);
        assert_eq!(container.header.num_functions, 2);
        assert_eq!(
            container
                .constant_pool
                .get_i32(ironplc_container::ConstantIndex::new(0))
                .unwrap(),
            10
        );

        // Function 0: init (RET_VOID only, no initial values)
        let init_bytecode = container
            .code
            .get_function_bytecode(ironplc_container::FunctionId::new(0))
            .unwrap();
        assert_eq!(init_bytecode, &[0x8C]);

        // Function 1: scan — LOAD_CONST_I32 pool:0, STORE_VAR_I32 var:0, RET_VOID
        let scan_bytecode = container
            .code
            .get_function_bytecode(ironplc_container::FunctionId::new(1))
            .unwrap();
        assert_eq!(scan_bytecode, &[0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x8C]);
    }

    #[test]
    fn compile_when_empty_program_then_produces_ret_void() {
        let source = "
PROGRAM main
  VAR
    x : INT;
  END_VAR
END_PROGRAM
";
        let (library, context) = parse(source);
        let container = crate::test_support::compile_analyzed(&library, &context).unwrap();

        // Should have two functions (init + scan), both just RET_VOID
        assert_eq!(container.header.num_functions, 2);
        let init_bytecode = container
            .code
            .get_function_bytecode(ironplc_container::FunctionId::new(0))
            .unwrap();
        assert_eq!(init_bytecode, &[0x8C]); // RET_VOID only
        let scan_bytecode = container
            .code
            .get_function_bytecode(ironplc_container::FunctionId::new(1))
            .unwrap();
        assert_eq!(scan_bytecode, &[0x8C]); // RET_VOID only
    }

    #[test]
    fn compile_when_duplicate_constants_then_deduplicates() {
        let source = "
PROGRAM main
  VAR
    x : DINT;
    y : DINT;
  END_VAR
  x := 10;
  y := 10;
END_PROGRAM
";
        let (library, context) = parse(source);
        let container = crate::test_support::compile_analyzed(&library, &context).unwrap();

        // Should only have one constant (10 is deduplicated)
        assert_eq!(container.constant_pool.len(), 1);
    }

    #[test]
    fn compile_when_variable_to_variable_assignment_then_load_store() {
        let source = "
PROGRAM main
  VAR
    x : DINT;
    y : DINT;
  END_VAR
  x := 10;
  y := x;
END_PROGRAM
";
        let (library, context) = parse(source);
        let container = crate::test_support::compile_analyzed(&library, &context).unwrap();

        assert_eq!(container.header.num_variables, 2);
        assert_eq!(container.header.num_functions, 2);

        // Function 1 (scan):
        // x := 10: LOAD_CONST_I32 pool:0
        // (store-load peephole): DUP, STORE_VAR_I32 var:0, NOP, NOP
        // y := x:  STORE_VAR_I32 var:1
        // RET_VOID
        let bytecode = container
            .code
            .get_function_bytecode(ironplc_container::FunctionId::new(1))
            .unwrap();
        assert_eq!(
            bytecode,
            &[
                0x00, 0x00, 0x00, // LOAD_CONST_I32 pool:0
                0x91, // DUP (store-load optimization)
                0x10, 0x00, 0x00, // STORE_VAR_I32 var:0
                0x10, 0x01, 0x00, // STORE_VAR_I32 var:1
                0x8C, // RET_VOID
            ]
        );
    }

    #[test]
    fn compile_when_negative_constant_then_produces_container() {
        let source = "
PROGRAM main
  VAR
    x : DINT;
  END_VAR
  x := -5;
END_PROGRAM
";
        let (library, context) = parse(source);
        let container = crate::test_support::compile_analyzed(&library, &context).unwrap();

        assert_eq!(
            container
                .constant_pool
                .get_i32(ironplc_container::ConstantIndex::new(0))
                .unwrap(),
            -5
        );

        // Function 1 (scan): LOAD_CONST_I32 pool:0 (-5), STORE_VAR_I32 var:0, RET_VOID
        let bytecode = container
            .code
            .get_function_bytecode(ironplc_container::FunctionId::new(1))
            .unwrap();
        assert_eq!(bytecode, &[0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x8C]);
    }

    #[test]
    fn compile_when_simple_if_then_succeeds() {
        let source = "
PROGRAM main
  VAR
    x : DINT;
  END_VAR
  IF x > 0 THEN
    x := 1;
  END_IF;
END_PROGRAM
";
        let (library, context) = parse(source);
        let result = crate::test_support::compile_analyzed(&library, &context);

        assert!(result.is_ok());
    }

    #[test]
    fn compile_when_for_non_constant_step_then_p9999_error() {
        let source = "
PROGRAM main
  VAR
    x : DINT;
    s : DINT;
  END_VAR
  FOR x := 1 TO 10 BY s DO
    x := x;
  END_FOR;
END_PROGRAM
";
        let (library, context) = parse(source);
        let result = crate::test_support::compile_analyzed(&library, &context);

        assert!(result.is_err());
        let diagnostic = result.unwrap_err();
        assert_eq!(diagnostic.code, "P9999");
    }

    #[test]
    fn compile_when_byte_variable_then_produces_container() {
        let source = "
PROGRAM main
  VAR
    x : BYTE;
  END_VAR
  x := BYTE#42;
END_PROGRAM
";
        let (library, context) = parse(source);
        let container = crate::test_support::compile_analyzed(&library, &context).unwrap();

        assert_eq!(container.header.num_variables, 1);
        assert_eq!(
            container
                .constant_pool
                .get_i32(ironplc_container::ConstantIndex::new(0))
                .unwrap(),
            42
        );
    }

    #[test]
    fn compile_when_dword_bit_string_literal_then_loads_constant() {
        let source = "
PROGRAM main
  VAR
    x : DWORD;
  END_VAR
  x := DWORD#16#FF;
END_PROGRAM
";
        let (library, context) = parse(source);
        let container = crate::test_support::compile_analyzed(&library, &context).unwrap();

        assert_eq!(container.header.num_variables, 1);
        assert_eq!(
            container
                .constant_pool
                .get_i32(ironplc_container::ConstantIndex::new(0))
                .unwrap(),
            255
        );
    }

    #[test]
    fn compile_when_user_function_with_real_comparison_then_produces_container() {
        let source = "
FUNCTION SIGN_R : BOOL
VAR_INPUT
    in : REAL;
END_VAR
    SIGN_R := in < 0.0;
END_FUNCTION
PROGRAM main
VAR
    result : BOOL;
END_VAR
    result := SIGN_R(in := 2.5);
END_PROGRAM
";
        let (library, context) = parse(source);
        let container = crate::test_support::compile_analyzed(&library, &context).unwrap();

        // Should have 3 functions: init, scan, SIGN_R
        assert_eq!(container.header.num_functions, 3);
    }
}
