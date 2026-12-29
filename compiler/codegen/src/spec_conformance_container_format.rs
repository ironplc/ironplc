//! Spec conformance tests for what the compiler writes into the container
//! header (`REQ-CF-codegen-*`).
//!
//! The container crate owns the rest of `bytecode-container-format.md`; the
//! requirements here are claims about compiler output rather than about the
//! format, so they are verified where the output is produced.
//!
//! See `specs/design/spec-conformance-testing.md` for the mechanism.

use std::io::Cursor;

use ironplc_container::{integrity, FileHeader, HEADER_SIZE};
use ironplc_ir::FileId;
use ironplc_parser::options::CompilerOptions;
use rstest::rstest;
use spec_test_macro::spec_test;

/// Compiles `source` and returns the serialized bytes with the header parsed
/// back out of them, so every assertion is about what reaches the file.
fn compiled(source: &str) -> (Vec<u8>, FileHeader) {
    try_compiled(source, &CompilerOptions::default()).unwrap()
}

/// Compiles `source` under `options` as [`compiled`] does, or gives the
/// code of the problem the compiler reports.
fn try_compiled(source: &str, options: &CompilerOptions) -> Result<(Vec<u8>, FileHeader), String> {
    let library = ironplc_parser::parse_program(source, &FileId::default(), options).unwrap();
    let (analyzed, ctx) = ironplc_analyzer::stages::analyze(&[&library], options).unwrap();
    let container = crate::test_support::compile_analyzed(&analyzed, &ctx)
        .map_err(|diagnostic| diagnostic.code)?;
    let mut buf = Vec::new();
    container.write_to(&mut buf).unwrap();
    let header = FileHeader::read_from(&mut Cursor::new(&buf[..HEADER_SIZE])).unwrap();
    Ok((buf, header))
}

const ASSIGNMENT_PROGRAM: &str = "PROGRAM main
         VAR
             x : DINT;
         END_VAR
             x := 1;
         END_PROGRAM";

/// The bytes of one section, as the header's directory locates it.
fn section(buf: &[u8], offset: u32, size: u32) -> &[u8] {
    &buf[offset as usize..(offset + size) as usize]
}

/// REQ-CF-codegen-025: layout_hash is written as zeros — nothing computes
/// it yet.
#[spec_test(REQ_CF_codegen_025)]
fn container_spec_req_cf_025_layout_hash_is_written_as_zeros() {
    let (_, header) = compiled(ASSIGNMENT_PROGRAM);
    assert_eq!(header.layout_hash, integrity::NO_HASH);
}

/// REQ-CF-codegen-026: the compiler writes content_hash and debug_hash,
/// each reproducible from the section bytes it wrote.
#[spec_test(REQ_CF_codegen_026)]
fn container_spec_req_cf_026_content_and_debug_hashes_match_written_sections() {
    let (buf, header) = compiled(ASSIGNMENT_PROGRAM);

    let expected_content = integrity::content_hash(&integrity::Content {
        header: buf[..HEADER_SIZE].try_into().unwrap(),
        task_table: section(&buf, header.task_section_offset, header.task_section_size),
        type_section: section(&buf, header.type_section_offset, header.type_section_size),
        const_section: section(&buf, header.const_section_offset, header.const_section_size),
        code_section: section(&buf, header.code_section_offset, header.code_section_size),
    });
    assert_ne!(header.content_hash, integrity::NO_HASH);
    assert_eq!(header.content_hash, expected_content);

    let debug = section(&buf, header.debug_section_offset, header.debug_section_size);
    assert_ne!(debug.len(), 0);
    assert_ne!(header.debug_hash, integrity::NO_HASH);
    assert_eq!(header.debug_hash, integrity::debug_hash(debug));
}

/// The most variable-table slots one generated function takes. Its prologue
/// sets each local, so a function of many more would outgrow the bytecode a
/// line map entry can address before the table filled.
const FUNCTION_SLOTS: usize = 4096;

/// Functions that take `slots` variable-table slots between them, each its
/// `INT` locals and its result, and the statements of `main` that call
/// them, which lay each one out.
fn functions_taking(slots: usize) -> (String, String) {
    let mut functions = String::new();
    let mut calls = String::new();
    let mut left = slots;
    let mut function = 0;
    while left > 0 {
        let taken = left.min(FUNCTION_SLOTS);
        let locals: String = (1..taken).map(|i| format!("x{i} : INT; ")).collect();
        let vars = if locals.is_empty() {
            String::new()
        } else {
            format!("VAR {locals}END_VAR")
        };
        functions.push_str(&format!(
            "FUNCTION f{function} : INT {vars} f{function} := 1; END_FUNCTION\n"
        ));
        calls.push_str(&format!("y := f{function}();\n"));
        left -= taken;
        function += 1;
    }
    (functions, calls)
}

/// A program whose variables take `slots` variable-table slots: `main`'s
/// `y`, then the functions it calls.
fn program_taking(slots: usize) -> String {
    let (functions, calls) = functions_taking(slots - 1);
    format!("{functions}PROGRAM main VAR y : INT; END_VAR {calls} END_PROGRAM")
}

/// REQ-CF-codegen-035: a program that takes every slot of the variable
/// table compiles, and `num_variables` counts them all.
#[spec_test(REQ_CF_codegen_035)]
fn container_spec_req_cf_035_when_program_takes_65535_slots_then_num_variables_counts_them() {
    let (_, header) = compiled(&program_taking(65_535));

    assert_eq!(header.num_variables, 65_535);
}

/// REQ-CF-codegen-035: a program that takes one slot more than the
/// variable table holds is P9997. Before, `num_variables` and every index
/// were taken modulo 65,536, so the container's variables aliased.
#[spec_test(REQ_CF_codegen_035)]
fn container_spec_req_cf_035_when_program_takes_65536_slots_then_p9997() {
    let result = try_compiled(&program_taking(65_536), &CompilerOptions::default());

    assert_eq!(result.err().as_deref(), Some("P9997"));
}

/// A program whose functions take `slots` variable-table slots, after
/// `main`'s `y` and `inst`, then the copy slot of the block `Fb`'s one
/// field, then the result slot of its method `m`.
fn program_with_method_after(slots: usize) -> String {
    let (functions, calls) = functions_taking(slots);
    format!(
        "{functions}
         FUNCTION_BLOCK Fb
           VAR a : INT; END_VAR
           METHOD m : INT m := a; END_METHOD
         END_FUNCTION_BLOCK
         PROGRAM main VAR y : INT; inst : Fb; END_VAR {calls} y := inst.m(); END_PROGRAM"
    )
}

/// REQ-CF-codegen-035: a function block's copy slots and its methods'
/// slots count toward the table: a method's result slot that is past the
/// last slot of the table is P9997, and one at most at the last compiles.
#[spec_test(REQ_CF_codegen_035)]
fn container_spec_req_cf_035_when_method_result_slot_past_table_then_p9997() {
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };

    // `a` takes slot 65,532 and `m`'s result slot 65,533.
    assert!(try_compiled(&program_with_method_after(65_530), &options).is_ok());
    // `a` takes slot 65,534, the last, and `m`'s result has none.
    assert_eq!(
        try_compiled(&program_with_method_after(65_532), &options)
            .err()
            .as_deref(),
        Some("P9997")
    );
}

/// A program whose functions take `slots` variable-table slots, after
/// `main`'s `y` and `inst`, then the copy slot of the block `Fb`'s one
/// field, then the slot of its `VAR_TEMP`.
fn program_with_temporary_after(slots: usize) -> String {
    let (functions, calls) = functions_taking(slots);
    format!(
        "{functions}
         FUNCTION_BLOCK Fb
           VAR a : INT; END_VAR
           VAR_TEMP t : INT; END_VAR
           t := a + 1;
           a := t;
         END_FUNCTION_BLOCK
         PROGRAM main VAR y : INT; inst : Fb; END_VAR {calls} inst(); y := inst.a; END_PROGRAM"
    )
}

/// REQ-CF-codegen-035: the slot of a function block's `VAR_TEMP`, after its
/// copy slots, counts toward the table: one past the last slot of the table
/// is P9997, and one at the last compiles.
#[spec_test(REQ_CF_codegen_035)]
fn container_spec_req_cf_035_when_block_var_temp_slot_past_table_then_p9997() {
    let options = CompilerOptions::default();

    // `a` takes slot 65,533 and `t` slot 65,534, the last.
    assert!(try_compiled(&program_with_temporary_after(65_531), &options).is_ok());
    // `a` takes slot 65,534, the last, and `t` has none.
    assert_eq!(
        try_compiled(&program_with_temporary_after(65_532), &options)
            .err()
            .as_deref(),
        Some("P9997")
    );
}

/// Blocks in which a block that takes a copy of an inherited method
/// (`S1`'s of `Check`) comes before blocks that declare methods of their
/// own (`T`'s `Bump`, `S2`'s `Near2`). The layout numbers every block's
/// methods before every copy, but compiles each block's methods and copies
/// together.
const COPY_BEFORE_METHODS: &str = "
FUNCTION_BLOCK BASE
  VAR_OUTPUT n : INT; END_VAR
  METHOD PUBLIC Check
    VAR_INPUT e : LREAL; a : LREAL; END_VAR
    IF e <> a THEN n := n + 1; END_IF;
  END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK T EXTENDS BASE
  VAR_OUTPUT m : INT; END_VAR
  METHOD PUBLIC Bump
    VAR_INPUT x : LREAL; y : LREAL; END_VAR
    IF x <> y THEN m := m + 10; END_IF;
  END_METHOD
  Bump(1.0, 2.0);
END_FUNCTION_BLOCK
FUNCTION_BLOCK S2 EXTENDS BASE
  METHOD PRIVATE Near2
    VAR_INPUT e : LREAL; a : LREAL; END_VAR
    Check(e := e, a := a);
  END_METHOD
  Near2(1.0, 2.0);
END_FUNCTION_BLOCK
FUNCTION_BLOCK S1 EXTENDS BASE
  Check(e := 1.0, a := 2.0);
END_FUNCTION_BLOCK
PROGRAM main
  VAR s1 : S1; s2 : S2; t : T; END_VAR
  s1(); s2(); t();
END_PROGRAM";

/// REQ-CF-codegen-036: each function, the copies of inherited methods
/// included, is in the function directory at the index of its id. Before,
/// a block's copies were listed before a later block's methods, whose ids
/// are lower, so a call ran another body.
#[spec_test(REQ_CF_codegen_036)]
fn container_spec_req_cf_036_when_copy_before_methods_then_each_function_at_its_id() {
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        ..CompilerOptions::default()
    };
    let library =
        ironplc_parser::parse_program(COPY_BEFORE_METHODS, &FileId::default(), &options).unwrap();
    let (analyzed, ctx) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
    let container = crate::test_support::compile_analyzed(&analyzed, &ctx).unwrap();

    let ids: Vec<u16> = container
        .code
        .functions
        .iter()
        .map(|entry| entry.function_id.raw())
        .collect();

    // init, scan, 4 block bodies, 3 methods and 2 copies.
    assert_eq!((0..11).collect::<Vec<u16>>(), ids);
}

/// The task names the container `source` compiles to records, read back
/// from the bytes it writes.
fn task_names(source: &str) -> Vec<(u16, String)> {
    let (buf, _) = compiled(source);
    let container = ironplc_container::Container::read_from(&mut Cursor::new(&buf)).unwrap();
    container
        .debug_section
        .map(|debug| debug.task_names)
        .unwrap_or_default()
        .into_iter()
        .map(|entry| (entry.task_index, entry.name))
        .collect()
}

/// REQ-CF-codegen-043: a task the source names is recorded under its
/// task-table index, with its name as written.
#[spec_test(REQ_CF_codegen_043)]
fn container_spec_req_cf_043_when_task_named_then_name_recorded_as_written() {
    let names = task_names(
        "CONFIGURATION config
           RESOURCE res ON PLC
             TASK Fast_Task (INTERVAL := T#10ms, PRIORITY := 1);
             PROGRAM p1 WITH Fast_Task : main;
           END_RESOURCE
         END_CONFIGURATION
         PROGRAM main
           VAR x : DINT; END_VAR
           x := 1;
         END_PROGRAM",
    );

    assert_eq!(names, vec![(0, "Fast_Task".to_string())]);
}

/// REQ-CF-codegen-044: the implicit task of a program without a
/// CONFIGURATION has no name, so nothing is recorded for it.
#[spec_test(REQ_CF_codegen_044)]
fn container_spec_req_cf_044_when_implicit_task_then_no_name_recorded() {
    assert_eq!(task_names(ASSIGNMENT_PROGRAM), vec![]);
}

/// An identifier of `bytes` bytes.
fn identifier(bytes: usize) -> String {
    format!("N{}", "x".repeat(bytes - 1))
}

/// A program that declares and assigns a variable called `name`.
fn variable_named(name: &str) -> String {
    format!("PROGRAM main VAR {name} : DINT; END_VAR {name} := 1; END_PROGRAM")
}

/// A program called `name`.
fn program_named(name: &str) -> String {
    format!("PROGRAM {name} VAR x : DINT; END_VAR x := 1; END_PROGRAM")
}

/// A program that calls a function called `name`.
fn function_named(name: &str) -> String {
    format!(
        "FUNCTION {name} : DINT VAR_INPUT a : DINT; END_VAR {name} := a; END_FUNCTION
         PROGRAM main VAR x : DINT; END_VAR x := {name}(a := 1); END_PROGRAM"
    )
}

/// A program with a variable of an enumeration type called `name`.
fn type_named(name: &str) -> String {
    format!(
        "TYPE {name} : (Red, Green); END_TYPE
         PROGRAM main VAR c : {name}; END_VAR c := Green; END_PROGRAM"
    )
}

/// A program with a variable of an enumeration that has a member called
/// `name`.
fn member_named(name: &str) -> String {
    format!(
        "TYPE Colour : (Red, {name}); END_TYPE
         PROGRAM main VAR c : Colour; END_VAR c := Red; END_PROGRAM"
    )
}

/// A program run by a task called `name`.
fn task_named(name: &str) -> String {
    format!(
        "CONFIGURATION config
           RESOURCE res ON PLC
             TASK {name} (INTERVAL := T#10ms, PRIORITY := 1);
             PROGRAM p1 WITH {name} : main;
           END_RESOURCE
         END_CONFIGURATION
         PROGRAM main VAR x : DINT; END_VAR x := 1; END_PROGRAM"
    )
}

/// REQ-CF-codegen-046: each name the debug section records holds at most
/// 255 bytes. Before, a longer one compiled, and its one-byte length cut
/// it, so the whole debug section did not read back.
#[spec_test(REQ_CF_codegen_046)]
#[rstest]
#[case::variable(variable_named)]
#[case::function(function_named)]
#[case::type_name(type_named)]
#[case::member(member_named)]
#[case::task(task_named)]
fn container_spec_req_cf_046_when_name_longer_than_255_bytes_then_p9997(
    #[case] source: fn(&str) -> String,
) {
    let result = try_compiled(&source(&identifier(256)), &CompilerOptions::default());

    assert_eq!(result.err().as_deref(), Some("P9997"));
}

/// REQ-CF-codegen-046: a name of 255 bytes fits, and the debug section
/// that holds it reads back.
#[spec_test(REQ_CF_codegen_046)]
#[rstest]
#[case::variable(variable_named)]
#[case::function(function_named)]
#[case::type_name(type_named)]
#[case::member(member_named)]
#[case::task(task_named)]
fn container_spec_req_cf_046_when_name_of_255_bytes_then_debug_section_reads_back(
    #[case] source: fn(&str) -> String,
) {
    let (buf, _) = compiled(&source(&identifier(255)));

    let container = ironplc_container::Container::read_from(&mut Cursor::new(&buf)).unwrap();
    assert!(container.debug_section.is_some());
}

/// REQ-CF-codegen-046: a name the compiler forms from one in the source
/// counts too: a program of 251 bytes has an initialization function
/// `<name>_init` of 256.
#[spec_test(REQ_CF_codegen_046)]
fn container_spec_req_cf_046_when_formed_name_longer_than_255_bytes_then_p9997() {
    let options = CompilerOptions::default();

    assert!(try_compiled(&program_named(&identifier(250)), &options).is_ok());
    assert_eq!(
        try_compiled(&program_named(&identifier(251)), &options)
            .err()
            .as_deref(),
        Some("P9997")
    );
}

/// REQ-CF-codegen-046: the container holds no source location, so the
/// problem names the name, by its start, and its length.
#[spec_test(REQ_CF_codegen_046)]
fn container_spec_req_cf_046_when_name_too_long_then_problem_names_it_and_its_length() {
    let options = CompilerOptions::default();
    let source = variable_named(&identifier(300));
    let library = ironplc_parser::parse_program(&source, &FileId::default(), &options).unwrap();
    let (analyzed, ctx) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();

    let diagnostic = crate::test_support::compile_analyzed(&analyzed, &ctx).unwrap_err();

    let described = diagnostic.described.join(", ");
    assert_eq!(diagnostic.code, "P9997");
    assert!(
        described.contains(&format!("name={}…", identifier(32))),
        "{described}"
    );
    assert!(described.contains("bytes=300"), "{described}");
}
