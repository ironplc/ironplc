//! Compiling a program, starting it, and looking at the VM's storage.

use ironplc_codegen::EmptyLookup;
use ironplc_container::{Container, VarIndex};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_project::MemoryBackedProject;
use ironplc_vm::test_support::{load_and_start, TestVm};
use ironplc_vm::{VariableView, VmBuffers, VmRunning};
use ironplc_vm_variables::{Variable, Variables};

/// Compiles `source` with the default options.
pub fn compile(source: &str) -> Container {
    compile_with(source, CompilerOptions::default())
}

/// Compiles `source` with `options` through the project's compile pipeline.
pub fn compile_with(source: &str, options: CompilerOptions) -> Container {
    let mut project = MemoryBackedProject::new(options);
    project.add_source(FileId::from_string("main.st"), source.to_owned());
    let output = ironplc_project::compile(&mut project, &EmptyLookup, Vec::new());
    assert!(
        output.diagnostics.is_empty(),
        "the program does not compile: {:?}",
        output.diagnostics
    );
    output
        .container
        .expect("a clean compile yields a container")
}

/// Loads `container` and starts it, which runs its init functions.
pub fn start<'a>(container: &'a Container, bufs: &'a mut VmBuffers) -> TestVm<'a> {
    load_and_start(container, bufs).expect("the program starts")
}

/// The variable `name` of `container`.
pub fn variable(container: &Container, name: &str) -> Variable {
    Variables::new(container)
        .expect("the container has a debug section")
        .find(name)
        .expect("the program declares the variable")
}

/// The slot index the debug section records for the variable `name`.
pub fn var_index(container: &Container, name: &str) -> VarIndex {
    container
        .debug_section
        .as_ref()
        .and_then(|debug| debug.program_variable(name))
        .expect("the program declares the variable")
        .var_index
}

/// The data-region offset of the string variable `name`.
pub fn string_offset(container: &Container, name: &str) -> u32 {
    let index = var_index(container, name);
    container
        .debug_section
        .as_ref()
        .and_then(|debug| debug.string_layouts.iter().find(|l| l.var_index == index))
        .expect("the string has a layout")
        .data_offset
}

/// Everything the VM stores for its variables: every slot, and the data
/// region.
#[derive(Debug, PartialEq)]
pub struct Storage {
    slots: Vec<u64>,
    data_region: Vec<u8>,
}

/// The VM's storage as it stands.
pub fn storage(vm: &impl VariableView) -> Storage {
    Storage {
        slots: (0..vm.num_variables())
            .map(|index| vm.read_variable_raw(VarIndex::new(index)).unwrap())
            .collect(),
        data_region: vm.data_region().to_vec(),
    }
}

/// Compiles `source` with `options`, starts it, and hands the container and
/// the running VM to `test`.
pub fn with_running(
    source: &str,
    options: CompilerOptions,
    test: impl FnOnce(&Container, &mut VmRunning<'_>),
) {
    let container = compile_with(source, options);
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    test(&container, &mut vm);
}
