//! Tests for the read-only variables the compiler records in the debug
//! section's Tag 11.
//!
//! Each test is the conformance test of a codegen-owned requirement of
//! value-level variable access (`REQ-VA-codegen-*`). The container crate owns the
//! sub-table's format; these requirements are claims about which variables
//! the compiler lists, so they are verified where the output is produced.
//! See `specs/design/vm-variable-access.md` §3.1.

use std::io::Cursor;

use ironplc_container::debug_section::read_only_reason;
use ironplc_container::Container;
use ironplc_ir::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use spec_test_macro::spec_test;

/// Compiles `source` under `options`, writes the container and reads it
/// back, so every assertion is about what reaches the file.
fn compiled(source: &str, options: &CompilerOptions) -> Container {
    let library = ironplc_parser::parse_program(source, &FileId::default(), options).unwrap();
    let (analyzed, ctx) = ironplc_analyzer::stages::analyze(&[&library], options).unwrap();
    let container = crate::test_support::compile_analyzed(&analyzed, &ctx).unwrap();
    let mut buf = Vec::new();
    container.write_to(&mut buf).unwrap();
    Container::read_from(&mut Cursor::new(&buf)).unwrap()
}

/// The read-only variables of `container`, by name, each with the reason it
/// is read-only, sorted by name.
fn read_only(container: &Container) -> Vec<(String, u8)> {
    let debug = container.debug_section.as_ref().unwrap();
    let mut entries: Vec<(String, u8)> = debug
        .read_only_vars
        .as_ref()
        .expect("the debug section records the read-only variables")
        .iter()
        .map(|entry| {
            let variable = debug
                .program_variables()
                .find(|variable| variable.var_index == entry.var_index)
                .expect("the entry names a program variable or global");
            (variable.name.clone(), entry.reason)
        })
        .collect();
    entries.sort();
    entries
}

/// REQ-VA-codegen-010: the compiler records the read-only variables even
/// when none is, as a table with no entries.
#[spec_test(REQ_VA_codegen_010)]
fn compile_when_no_read_only_variable_then_empty_table() {
    let container = compiled(
        "PROGRAM main
         VAR
             x : DINT;
         END_VAR
             x := x + 1;
         END_PROGRAM",
        &CompilerOptions::default(),
    );

    let debug = container.debug_section.as_ref().unwrap();
    assert_eq!(debug.read_only_vars, Some(vec![]));
}

/// REQ-VA-codegen-011: every program variable and global that is `CONSTANT`,
/// declared or inferred, is read-only because it is `CONSTANT`; one the
/// program writes is not read-only.
#[spec_test(REQ_VA_codegen_011)]
fn compile_when_constant_variables_then_read_only_because_constant() {
    let container = compiled(
        "CONFIGURATION config
           VAR_GLOBAL CONSTANT limit : DINT := 10; END_VAR
           RESOURCE res ON PLC
             VAR_GLOBAL inferred_global : DINT := 2; written_global : DINT := 3; END_VAR
             TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
             PROGRAM inst WITH plc_task : main;
           END_RESOURCE
         END_CONFIGURATION
         PROGRAM main
         VAR_EXTERNAL CONSTANT limit : DINT; END_VAR
         VAR_EXTERNAL inferred_global : DINT; written_global : DINT; END_VAR
         VAR CONSTANT declared : DINT := 1; END_VAR
         VAR inferred : DINT := 2; written : DINT := 3; END_VAR
             written := declared + inferred + limit + inferred_global;
             written_global := written;
         END_PROGRAM",
        &CompilerOptions::default(),
    );

    let constant = read_only_reason::CONSTANT;
    assert_eq!(
        read_only(&container),
        vec![
            ("declared".to_string(), constant),
            ("inferred".to_string(), constant),
            ("inferred_global".to_string(), constant),
            ("limit".to_string(), constant),
        ]
    );
}

/// REQ-VA-codegen-012: every global the compiler provides is read-only
/// because the VM maintains it.
#[spec_test(REQ_VA_codegen_012)]
fn compile_when_compiler_provided_globals_then_read_only_because_maintained() {
    let container = compiled(
        "CONFIGURATION config
           RESOURCE res ON PLC
             TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
             PROGRAM inst WITH plc_task : main;
           END_RESOURCE
         END_CONFIGURATION
         PROGRAM main
         VAR t : TIME; END_VAR
         VAR_EXTERNAL __SYSTEM_UP_TIME : TIME; END_VAR
             t := __SYSTEM_UP_TIME;
         END_PROGRAM",
        &CompilerOptions::from_dialect(Dialect::Rusty),
    );

    let maintained = read_only_reason::MAINTAINED_BY_VM;
    assert_eq!(
        read_only(&container),
        vec![
            ("__SYSTEM_TIME_OF_DAY".to_string(), maintained),
            ("__SYSTEM_UP_LTIME".to_string(), maintained),
            ("__SYSTEM_UP_TIME".to_string(), maintained),
        ]
    );
}
