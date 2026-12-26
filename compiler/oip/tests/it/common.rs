//! Compiling a program to the container and lowered program OIP output is
//! written from.

use ironplc_codegen::EmptyLookup;
use ironplc_container::Container;
use ironplc_dsl::core::FileId;
use ironplc_ir::lowered::Program;
use ironplc_oip::listing::{list, Listing};
use ironplc_parser::options::CompilerOptions;
use ironplc_project::{MemoryBackedProject, Project};

/// A program the compiler accepted.
pub struct Compiled {
    pub container: Container,
    pub container_bytes: Vec<u8>,
    pub program: Program,
}

/// Compiles `source` with the default options.
pub fn compile(source: &str) -> Compiled {
    compile_with(source, CompilerOptions::default())
}

/// Compiles `source` with `options`.
pub fn compile_with(source: &str, options: CompilerOptions) -> Compiled {
    let mut project = MemoryBackedProject::new(options);
    project.add_source(FileId::from_string("main.st"), source.to_owned());
    let output = ironplc_project::compile(&mut project, &EmptyLookup, Vec::new());
    assert!(
        output.diagnostics.is_empty(),
        "the program does not compile: {:?}",
        output.diagnostics
    );
    let container = output
        .container
        .expect("a clean compile yields a container");
    let mut container_bytes = Vec::new();
    container.write_to(&mut container_bytes).unwrap();
    let program = project
        .lowered_program()
        .expect("a clean compile lowers the program")
        .clone();
    Compiled {
        container,
        container_bytes,
        program,
    }
}

/// The listing of `compiled`.
pub fn listing(compiled: &Compiled) -> Listing {
    list(&compiled.program, &compiled.container).unwrap()
}

/// A conveyor line: one program instance under a cyclic task, with inputs,
/// outputs, located variables and a global.
pub const LINE: &str = "
PROGRAM Conveyor
  VAR_INPUT Eye : BOOL; END_VAR
  VAR_OUTPUT Run : BOOL; Count : DINT; END_VAR
  VAR
    Speed : REAL := 1.5;
    Start AT %IX0.3 : BOOL;
    Lamp AT %QX0.0 : BOOL;
    Marker AT %MW2 : INT;
    Limit : INT := 10;
    Label : STRING[10];
  END_VAR
  Run := Eye OR Start;
  Lamp := Run;
  IF Run THEN Count := Count + 1; END_IF;
END_PROGRAM
CONFIGURATION Cfg
  RESOURCE Res ON PLC
    VAR_GLOBAL Alarm : BOOL; Sensor AT %IW4 : INT; END_VAR
    TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Line WITH Fast : Conveyor;
  END_RESOURCE
END_CONFIGURATION
";

/// A program without a configuration, which runs as an implicit instance
/// under the implicit freewheeling task.
pub const BARE: &str = "
PROGRAM Main
  VAR_INPUT a : INT; END_VAR
  VAR_OUTPUT b : INT; END_VAR
  b := a * 2;
END_PROGRAM
";
