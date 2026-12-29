//! End-to-end tests for the debug section's LINE_MAP (tag 1) +
//! SOURCE_FILE_TABLE (tag 6).
//!
//! These tests parse a real `.st` source string, run the full
//! codegen pipeline with a [`SourceLookup`] that returns the bytes,
//! and assert on:
//!
//! - One `SourceFileEntry` per registered POU file, with a BLAKE3
//!   hash matching `blake3::hash(source)`.
//! - At least one `LineMapEntry` per statement, with
//!   `(source_line, source_column)` matching the position of that
//!   statement in the source, and `file_id` pointing at the right
//!   `SourceFileEntry`.
//! - Every `bytecode_offset` lands on an instruction boundary in the
//!   optimized function bytecode (the optimizer offset-remap is wired
//!   up correctly).

use std::collections::HashMap;

use ironplc_analyzer::stages::analyze;
use ironplc_analyzer::CleanAnalysis;
use ironplc_codegen::{compile, SourceLookup};
use ironplc_container::opcode;
use ironplc_container::{FunctionId, LineMapEntry, SourceFileId, SOURCE_FILE_HASH_LEN};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_parser::parse_program;
use rstest::rstest;

/// `SourceLookup` impl backed by an in-memory map. Mirrors the
/// adapter the CLI uses.
struct MapLookup(HashMap<FileId, Vec<u8>>);

impl SourceLookup for MapLookup {
    fn source_bytes(&self, file_id: &FileId) -> Option<&[u8]> {
        self.0.get(file_id).map(Vec::as_slice)
    }
}

/// Parses `source`, runs the analyzer, and compiles with a
/// `SourceLookup` that returns the original bytes. Returns the
/// container plus the FileId used for parsing so tests can assert
/// against it.
fn compile_with_source(source: &str) -> (ironplc_container::Container, FileId) {
    let file_id = FileId::from_string("test.st");
    let options = CompilerOptions::default();
    let library = parse_program(source, &file_id, &options).unwrap();
    let (analyzed, ctx) = analyze(&[&library], &options).unwrap();

    let mut bytes_map = HashMap::new();
    bytes_map.insert(file_id.clone(), source.as_bytes().to_vec());
    let lookup = MapLookup(bytes_map);

    let program = ironplc_lowering::lower(&CleanAnalysis::new(&analyzed, &ctx).unwrap()).unwrap();
    let container = compile(&program, &lookup).unwrap();
    (container, file_id)
}

#[test]
fn line_map_when_program_has_assignment_statements_then_each_gets_an_entry() {
    let source =
        "PROGRAM main\n  VAR x : DINT; y : DINT; END_VAR\n  x := 10;\n  y := 20;\nEND_PROGRAM\n";
    let (container, _) = compile_with_source(source);
    let debug = container.debug_section.as_ref().unwrap();

    // SOURCE_FILE_TABLE: one entry for the program's file, BLAKE3
    // hash matches the source bytes.
    assert_eq!(debug.source_files.len(), 1);
    let expected_hash: [u8; SOURCE_FILE_HASH_LEN] = *blake3::hash(source.as_bytes()).as_bytes();
    assert_eq!(debug.source_files[0].content_hash, expected_hash);

    // LINE_MAP: at least one entry per statement that emitted opcodes.
    // The two assignments are on lines 3 and 4. The init function gets
    // its own entries (variable initialization), so we filter to the
    // scan function which contains the body statements.
    let scan_entries: Vec<&LineMapEntry> = debug
        .line_map
        .iter()
        .filter(|e| e.function_id == FunctionId::SCAN)
        .collect();
    let scan_lines: Vec<u16> = scan_entries.iter().map(|e| e.source_line.raw()).collect();
    assert!(
        scan_lines.contains(&3),
        "expected SCAN line_map to cover line 3 (x := 10), got {scan_lines:?}",
    );
    assert!(
        scan_lines.contains(&4),
        "expected SCAN line_map to cover line 4 (y := 20), got {scan_lines:?}",
    );

    // Every line_map entry references file_id 0 (the only registered
    // source file).
    for entry in &debug.line_map {
        assert_eq!(entry.file_id, SourceFileId::new(0));
    }
}

#[test]
fn line_map_when_empty_program_then_source_file_table_still_populated_with_zero_hash_for_no_bytes()
{
    // Compile with an empty lookup — no bytes mean an all-zero hash
    // (the spec's "drift check unavailable" sentinel) and no
    // line-map entries (the emitter skips set_source_position when
    // no source bytes are cached).
    let file_id = FileId::from_string("nobytes.st");
    let source = "PROGRAM main\n  VAR x : DINT; END_VAR\n  x := 1;\nEND_PROGRAM\n";
    let options = CompilerOptions::default();
    let library = parse_program(source, &file_id, &options).unwrap();
    let (analyzed, ctx) = analyze(&[&library], &options).unwrap();

    let program = ironplc_lowering::lower(&CleanAnalysis::new(&analyzed, &ctx).unwrap()).unwrap();
    let container = compile(&program, &ironplc_codegen::EmptyLookup).unwrap();
    let debug = container.debug_section.as_ref().unwrap();

    // Source file is still registered (so file_ids resolve) but the
    // hash is all-zero.
    assert_eq!(debug.source_files.len(), 1);
    assert_eq!(
        debug.source_files[0].content_hash,
        [0u8; SOURCE_FILE_HASH_LEN]
    );
    // No line-map entries — without source bytes we can't compute
    // (line, column), so we don't record anything.
    assert!(
        debug.line_map.is_empty(),
        "expected empty line_map for EmptyLookup, got {:?}",
        debug.line_map
    );
}

#[test]
fn line_map_when_optimizer_runs_then_bytecode_offsets_are_on_instruction_boundaries() {
    // Use a program whose peephole optimizer will visibly fold
    // instructions. `x := x` (self-assignment) is one of the
    // patterns the optimizer collapses; verify any remaining line-map
    // entries point at valid instruction starts in the optimized
    // bytecode.
    let source = "PROGRAM main\n  VAR x : DINT; END_VAR\n  x := 10;\n  x := x + 5;\nEND_PROGRAM\n";
    let (container, _) = compile_with_source(source);
    let debug = container.debug_section.as_ref().unwrap();

    for entry in &debug.line_map {
        let bytecode = container
            .code
            .get_function_bytecode(entry.function_id)
            .unwrap();
        let offset = entry.bytecode_offset as usize;
        assert!(
            offset < bytecode.len(),
            "line_map offset {offset} is past end of function bytecode ({} bytes)",
            bytecode.len(),
        );
        // Walk the bytecode from the start and confirm `offset` is
        // one of the instruction starts. This is a coarse check —
        // we just decode opcode arg-counts and skip — but it catches
        // off-by-one remap bugs that would put offsets in the middle
        // of multi-byte instructions.
        let mut pc = 0usize;
        let mut hit = false;
        while pc < bytecode.len() {
            if pc == offset {
                hit = true;
                break;
            }
            let op = bytecode[pc];
            pc += opcode::instruction_size(op);
        }
        assert!(
            hit,
            "line_map offset {offset} (function {:?}) does not land on an instruction \
             boundary in the optimized bytecode {:02X?}",
            entry.function_id, bytecode,
        );
    }
}

/// A statement the optimizer removes leaves no instruction of its own, so the
/// statement after it keeps its line: a breakpoint there binds to it, and a
/// step stops at it.
#[rstest]
#[case::one_removed("n := n;\ni := 1;\ni := 2;\n", vec![4, 5])]
#[case::two_removed_in_a_row("n := n;\ni := i;\nn := 1;\ni := 2;\n", vec![5, 6])]
#[case::removed_between_statements("i := 1;\nn := n;\ni := 2;\n", vec![3, 5])]
fn line_map_when_optimizer_removes_statement_then_next_keeps_its_line(
    #[case] body: &str,
    #[case] expected: Vec<u16>,
) {
    assert_eq!(scan_lines(body), expected);
}

/// Loading a variable just stored is a `DUP` before the store, not an
/// instruction of the statement that loads it. That statement starts at its
/// next instruction, and both statements have a line.
#[test]
fn line_map_when_statement_loads_variable_just_stored_then_each_keeps_its_line() {
    assert_eq!(scan_lines("i := 1;\nn := i;\ni := 2;\n"), vec![3, 4, 5]);
}

/// The lines the line map gives the function named `name`, by its entry in
/// the function name table.
fn lines_of(container: &ironplc_container::Container, name: &str) -> Vec<u16> {
    let debug = container.debug_section.as_ref().unwrap();
    let function_id = debug
        .func_names
        .iter()
        .find(|entry| entry.name == name)
        .unwrap_or_else(|| panic!("no function named {name} in {:?}", debug.func_names))
        .function_id;
    debug
        .line_map
        .iter()
        .filter(|entry| entry.function_id == function_id)
        .map(|entry| entry.source_line.raw())
        .collect()
}

/// A statement of a function and of a function block, each compiled from
/// the lowered program, is at the line the lowered program gives it, and
/// each body is named in the function name table.
#[test]
fn line_map_when_function_and_block_statements_then_each_line_covered() {
    let source = "FUNCTION Twice : DINT\n  VAR_INPUT x : DINT; END_VAR\n  Twice := x * 2;\nEND_FUNCTION\nFUNCTION_BLOCK Count\n  VAR_OUTPUT n : DINT; END_VAR\n  n := n + 1;\nEND_FUNCTION_BLOCK\nPROGRAM main\n  VAR c : Count; y : DINT; END_VAR\n  c();\n  y := Twice(c.n);\nEND_PROGRAM\n";
    let (container, _) = compile_with_source(source);

    assert!(lines_of(&container, "twice").contains(&3));
    assert!(lines_of(&container, "COUNT").contains(&7));
    let main = lines_of(&container, "main");
    assert!(main.contains(&11) && main.contains(&12), "{main:?}");
}

/// The line and column of each entry the line map has for the scan body, in
/// bytecode order. The first line of `body` is line 3.
fn scan_positions(body: &str) -> Vec<(u16, u16)> {
    let source =
        format!("PROGRAM main\nVAR i : INT; n : INT; s : STRING[9]; END_VAR\n{body}END_PROGRAM\n");
    let (container, _) = compile_with_source(&source);
    let debug = container.debug_section.as_ref().unwrap();
    debug
        .line_map
        .iter()
        .filter(|e| e.function_id == FunctionId::SCAN)
        .map(|e| (e.source_line.raw(), e.source_column.raw()))
        .collect()
}

/// The lines the scan body's instructions belong to, in bytecode order.
fn scan_lines(body: &str) -> Vec<u16> {
    let positions = scan_positions(body);
    positions.into_iter().map(|(line, _)| line).collect()
}

/// A loop tests its condition, and a `FOR` increments, after the body. Those
/// instructions belong to the loop's line: on the body's last line, a debugger
/// stepping over a one-line body would run every iteration at once. The return
/// that ends the program is on the line that closes the loop.
#[rstest]
#[case::for_loop("FOR i := 1 TO 9 DO\nn := n + i;\nEND_FOR;\n", vec![3, 4, 3, 5])]
#[case::while_with_fused_test("WHILE i < 9 DO\ni := i + 1;\nEND_WHILE;\n", vec![3, 4, 3, 5])]
#[case::while_with_general_test("WHILE i < n DO\ni := i + 1;\nEND_WHILE;\n", vec![3, 4, 3, 5])]
#[case::repeat_with_fused_test("REPEAT\ni := i + 1;\nUNTIL i > 9\nEND_REPEAT;\n", vec![4, 5, 6])]
#[case::repeat_with_general_test("REPEAT\ni := i + 1;\nUNTIL i > n\nEND_REPEAT;\n", vec![4, 5, 6])]
fn line_map_when_loop_tests_after_its_body_then_test_is_on_the_loops_line(
    #[case] body: &str,
    #[case] expected: Vec<u16>,
) {
    assert_eq!(scan_lines(body), expected);
}

/// Testing the labels of an arm belongs to the `CASE`, and what runs once a
/// branch is done to the line that closes the statement. On the line emitted
/// last, either one shows a debugger in a branch that did not run.
#[rstest]
#[case::case_ends_body(
    "CASE i OF\n0: n := 1;\n1: n := 2;\nEND_CASE;\n",
    vec![3, 4, 3, 5, 3, 6]
)]
#[case::case_with_several_labels(
    "CASE i OF\n0, 5: n := 1;\n1..3: n := 2;\nEND_CASE;\n",
    vec![3, 4, 3, 5, 3, 6]
)]
#[case::case_with_else(
    "CASE i OF\n0: n := 1;\nELSE\nn := 2;\nEND_CASE;\n",
    vec![3, 4, 3, 6, 7]
)]
#[case::case_before_statement(
    "CASE i OF\n0: n := 1;\nEND_CASE;\nn := 3;\n",
    vec![3, 4, 3, 6]
)]
#[case::if_ends_body("IF i > 0 THEN\nn := 1;\nEND_IF;\n", vec![3, 4, 5])]
#[case::if_with_elsif(
    "IF i > 0 THEN\nn := 1;\nELSIF n > 0 THEN\nn := 2;\nEND_IF;\n",
    vec![3, 4, 5, 6, 7]
)]
#[case::if_before_statement("IF i > 0 THEN\nn := 1;\nEND_IF;\nn := 3;\n", vec![3, 4, 6])]
#[case::case_before_else(
    "IF n > 0 THEN\nCASE i OF\n0: n := 1;\nEND_CASE;\nELSE\nn := 2;\nEND_IF;\n",
    vec![3, 4, 5, 4, 6, 8, 9]
)]
fn line_map_when_branches_then_code_outside_them_is_not_on_their_lines(
    #[case] body: &str,
    #[case] expected: Vec<u16>,
) {
    assert_eq!(scan_lines(body), expected);
}

#[test]
fn line_map_when_statement_ends_body_then_return_is_at_its_closing_keyword() {
    let positions = scan_positions("CASE i OF\n0: n := 1;\n  END_CASE;\n");
    assert_eq!(positions.last(), Some(&(5, 3)));
}

/// These assignments lower to an `If` and to a `Case`, but no keyword closes
/// them: their last line is not somewhere to stop.
#[rstest]
#[case::lowers_to_if("s := SEL(i > 0,\n'a',\n'b');\n")]
#[case::lowers_to_case("s := MUX(i,\n'a',\n'b');\n")]
fn line_map_when_assignment_lowers_to_branches_then_stays_on_its_line(#[case] body: &str) {
    assert_eq!(scan_lines(body), vec![3]);
}
