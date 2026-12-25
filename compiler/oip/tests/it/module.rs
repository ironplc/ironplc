//! The shape of a composed module: its exports, imports and memory.

use ironplc_oip::{write, OipOptions, OipOutput};
use spec_test_macro::spec_test;
use wasmparser::{ExternalKind, Parser, Payload, TypeRef, ValType};

use crate::common::{compile, LINE};

fn output() -> OipOutput {
    let compiled = compile(LINE);
    write(
        &compiled.program,
        &compiled.container,
        "0.0.0",
        &OipOptions::default(),
    )
    .unwrap()
}

/// The module's function signatures, by index.
fn signatures(wasm: &[u8]) -> Vec<(Vec<ValType>, Vec<ValType>)> {
    let mut types = Vec::new();
    let mut functions = Vec::new();
    for section in Parser::new(0).parse_all(wasm) {
        match section.unwrap() {
            Payload::TypeSection(reader) => {
                for ty in reader.into_iter_err_on_gc_types() {
                    let ty = ty.unwrap();
                    types.push((ty.params().to_vec(), ty.results().to_vec()));
                }
            }
            Payload::ImportSection(reader) => {
                for imports in reader {
                    for import in imports.unwrap() {
                        let (_, import) = import.unwrap();
                        if let TypeRef::Func(index) = import.ty {
                            functions.push(types[index as usize].clone());
                        }
                    }
                }
            }
            Payload::FunctionSection(reader) => {
                for index in reader {
                    functions.push(types[index.unwrap() as usize].clone());
                }
            }
            _ => {}
        }
    }
    functions
}

fn exports(wasm: &[u8]) -> Vec<(String, ExternalKind, u32)> {
    let mut out = Vec::new();
    for section in Parser::new(0).parse_all(wasm) {
        if let Payload::ExportSection(reader) = section.unwrap() {
            for export in reader {
                let export = export.unwrap();
                out.push((export.name.to_string(), export.kind, export.index));
            }
        }
    }
    out
}

fn imports(wasm: &[u8]) -> Vec<(String, String, TypeRef)> {
    let mut out = Vec::new();
    for section in Parser::new(0).parse_all(wasm) {
        if let Payload::ImportSection(reader) = section.unwrap() {
            for imports in reader {
                for import in imports.unwrap() {
                    let (_, import) = import.unwrap();
                    out.push((
                        import.module.to_string(),
                        import.name.to_string(),
                        import.ty,
                    ));
                }
            }
        }
    }
    out
}

#[spec_test(REQ_OIP_oip_030)]
fn write_when_program_then_module_exports_oip_interface_functions() {
    let wasm = output().wasm;
    let exports = exports(&wasm);
    let signatures = signatures(&wasm);
    let function = |name: &str| {
        let (_, kind, index) = exports
            .iter()
            .find(|(n, _, _)| n == name)
            .unwrap_or_else(|| panic!("no export {name}"));
        assert_eq!(*kind, ExternalKind::Func, "{name}");
        signatures[*index as usize].clone()
    };
    assert_eq!(function("oip_interface"), (vec![], vec![ValType::I32]));
    assert_eq!(function("oip_init"), (vec![], vec![]));
    assert_eq!(function("oip_run_task"), (vec![ValType::I32], vec![]));
    assert!(exports
        .iter()
        .any(|(n, k, _)| n == "memory" && *k == ExternalKind::Memory));
    assert!(!exports
        .iter()
        .any(|(n, _, _)| n == "oip_force" || n == "_initialize"));
}

#[spec_test(REQ_OIP_oip_032)]
fn write_when_program_then_module_imports_only_now_ns_and_fault() {
    let wasm = output().wasm;
    let signatures = signatures(&wasm);
    let imports = imports(&wasm);
    let mut names: Vec<(&str, &str)> = imports
        .iter()
        .map(|(m, n, _)| (m.as_str(), n.as_str()))
        .collect();
    names.sort();
    assert_eq!(names, vec![("oip", "fault"), ("oip", "now_ns")]);
    // Imported functions come first in the function index space, in import
    // order.
    for (position, (_, name, _)) in imports.iter().enumerate() {
        let expected = match name.as_str() {
            "now_ns" => (vec![], vec![ValType::I64]),
            _ => (vec![ValType::I32, ValType::I32, ValType::I32], vec![]),
        };
        assert_eq!(signatures[position], expected, "{name}");
    }
}

#[spec_test(REQ_OIP_oip_033)]
fn write_when_program_then_memory_is_64_mib_and_fixed() {
    let wasm = output().wasm;
    let mut memories = Vec::new();
    for section in Parser::new(0).parse_all(&wasm) {
        if let Payload::MemorySection(reader) = section.unwrap() {
            for memory in reader {
                memories.push(memory.unwrap());
            }
        }
    }
    assert_eq!(memories.len(), 1);
    let pages = (64u64 << 20) / 65_536;
    assert_eq!(memories[0].initial, pages);
    assert_eq!(memories[0].maximum, Some(pages));
}
