//! Parse, compile and run helpers shared by the codegen integration tests.

use ironplc_analyzer::{CleanAnalysis, LibraryFiles, SemanticContext};
use ironplc_codegen::compile;
use ironplc_container::Container;
use ironplc_dsl::common::Library;
use ironplc_dsl::core::FileId;
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_parser::options::{BaseSetName, CompilerOptions};
use ironplc_parser::parse_program;
use ironplc_vm::test_support::{load_and_start, TestVm};
use ironplc_vm::{FaultContext, VmBuffers};
use std::time::Duration;

use super::backend::{compile_on_every_backend, run as run_program, Fault, Program, Reference};
use super::session::Session;
use super::value::Value;

/// Options for programs that use bit strings the way CODESYS and TwinCAT do: an
/// integer whose width its context decides, such as `TRUNC(r)`, assigned to a
/// `BYTE`/`WORD`/`DWORD`/`LWORD` (ADR-0067) and arithmetic on a bit string
/// (ADR-0053). The strict default rejects both.
pub fn bit_string_options() -> CompilerOptions {
    CompilerOptions {
        allow_untyped_int_to_bit_string: true,
        allow_bit_string_arithmetic: true,
        ..CompilerOptions::default()
    }
}

/// Parses an IEC 61131-3 source string and runs type resolution via the analyzer.
///
/// The analyzer populates `Expr.expr_type` and resolves type aliases in
/// variable declarations, which codegen requires.
///
/// Under the `twincat` base set, the program references `Tc2_Standard`, as
/// nearly every TwinCAT project does: TwinCAT has its counters, timers, edge
/// detectors and string functions only through that library.
pub fn parse(source: &str, options: &CompilerOptions) -> (Library, SemanticContext) {
    let library = parse_program(source, &FileId::default(), options).unwrap();
    let mut files = LibraryFiles::new();
    if options.base_set == BaseSetName::TwinCat {
        files.activate_definition("Tc2_Standard");
    }
    let (analyzed, ctx) =
        ironplc_analyzer::stages::analyze_with_library_files(&[&library], &files, options).unwrap();
    (analyzed, ctx)
}

/// Parses, analyzes, and compiles an IEC 61131-3 source string into a Container.
pub fn parse_and_compile(source: &str, options: &CompilerOptions) -> Container {
    try_parse_and_compile(source, options).unwrap()
}

/// Like [`parse_and_compile`], but returns the Result so callers can test error cases.
pub fn try_parse_and_compile(
    source: &str,
    options: &CompilerOptions,
) -> Result<Container, Diagnostic> {
    let (library, context) = parse(source, options);
    compile_analyzed(&library, &context, options)
}

/// Compiles an analyzed library, such as user source analyzed together with a
/// bundled library, into the reference backend's program.
///
/// The library is compiled on every backend ([`compile_on_every_backend`]):
/// every backend must compile it, or every backend fail to; a disagreement
/// fails the test.
pub fn compile_analyzed(
    library: &Library,
    context: &SemanticContext,
    options: &CompilerOptions,
) -> Result<Program<Reference>, Diagnostic> {
    compile_on_every_backend(library, context, options, false)
}

/// Like [`compile_analyzed`], for a program the test will run: one scan on
/// each backend must also leave every variable with the same value, or every
/// backend trap. A test that only compiles does not run a scan, since its
/// program may never finish one.
pub fn compile_to_run(
    library: &Library,
    context: &SemanticContext,
    options: &CompilerOptions,
) -> Result<Program<Reference>, Diagnostic> {
    compile_on_every_backend(library, context, options, true)
}

/// Parses, analyzes and compiles `source` with [`compile_to_run`].
pub fn parse_and_compile_to_run(source: &str, options: &CompilerOptions) -> Program<Reference> {
    let (library, context) = parse(source, options);
    compile_to_run(&library, &context, options).unwrap()
}

/// Compiles an analyzed library on the VM's bytecode backend: lowers it, as
/// the project does, with the policies the analysis ran with, then compiles
/// the lowered program. The first problem lowering reports fails the
/// compilation.
pub(super) fn compile_on_vm(
    library: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> Result<Container, Diagnostic> {
    let analysis = CleanAnalysis::new(library, context).expect("analysis reported diagnostics");
    let program = ironplc_lowering::lower(&analysis).map_err(|diagnostics| {
        diagnostics
            .into_iter()
            .next()
            .unwrap_or_else(Diagnostic::internal_error)
    })?;
    let compiled = compile(&program, &ironplc_codegen::EmptyLookup);
    if let Ok(container) = &compiled {
        dump_container(container);
    }
    compiled
}

/// Writes `container` into the directory the `IRONPLC_CONTAINER_DUMP`
/// environment variable names, when it names one. The `container-dump`
/// recipe of `compiler/justfile` sets it, so that the containers of two
/// versions of the compiler can be compared byte for byte (`container-diff`).
///
/// The file is named by the test, which the test thread is named after, and
/// the number of containers the thread compiled before it, so the same
/// compilation has the same name in every run.
fn dump_container(container: &Container) {
    thread_local!(static COMPILED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
    let Some(dir) = std::env::var_os("IRONPLC_CONTAINER_DUMP") else {
        return;
    };
    let sequence = COMPILED.with(|compiled| compiled.replace(compiled.get() + 1));
    let test = std::thread::current()
        .name()
        .unwrap_or("main")
        .replace("::", ".");
    let path = std::path::Path::new(&dir).join(format!("{test}.{sequence}.iplc"));
    let mut bytes = Vec::new();
    container
        .write_to(&mut bytes)
        .expect("a compiled container can be written");
    std::fs::write(&path, bytes).expect("cannot write the container dump");
}

/// Parses, analyzes, compiles, and runs one scan cycle, returning `Err` on VM trap.
/// Use this to test that certain programs produce runtime traps.
pub fn parse_and_try_run(
    source: &str,
    options: &CompilerOptions,
) -> Result<(Container, VmBuffers), FaultContext> {
    let (library, context) = parse(source, options);
    let container = compile_to_run(&library, &context, options).unwrap();
    let bufs = run_one_scan(&container)?;
    Ok((container, bufs))
}

/// Loads `container` and runs one scan cycle, returning `Err` on VM trap.
pub fn run_one_scan(container: &Container) -> Result<VmBuffers, FaultContext> {
    let mut bufs = VmBuffers::from_container(container);
    {
        let mut vm = load_and_start(container, &mut bufs)?;
        assert_stack_balanced(&vm, "after init");
        vm.run_round(Duration::ZERO)?;
        assert_stack_balanced(&vm, "after scan round");
    }
    Ok(bufs)
}

/// Asserts the VM's operand stack is empty.
///
/// Every function body is stack-balanced, so a completed scan must leave
/// the operand stack exactly as it found it. Nothing truncates that buffer
/// between rounds (`compiler/vm/src/stack.rs` has no `clear`, and
/// `run_round` does not call `truncate_by`), so a single leaked slot
/// survives every subsequent round and accumulates until the stack
/// overflows -- surfacing as a `Trap::StackOverflow` arbitrarily far in
/// time and code from the codegen path that leaked it.
///
/// Calling this from the shared harness makes every end-to-end test in
/// this suite a balance regression test, including tests written long
/// after this check was added.
pub fn assert_stack_balanced(vm: &ironplc_vm::VmRunning<'_>, phase: &str) {
    assert_eq!(
        vm.operand_stack_depth(),
        0,
        "operand stack not empty {phase}: {} value(s) left behind",
        vm.operand_stack_depth()
    );
}

/// Parses, analyzes, compiles, and runs a multi-round test scenario on the
/// VM itself, for tests whose subject is the VM's API.
///
/// The closure receives the container, to find a variable's slot with
/// [`vm_var_index`](super::vm_var_index), and a mutable VM reference so it can
/// write variables, run multiple rounds, and read back results.
pub fn parse_and_run_rounds(
    source: &str,
    options: &CompilerOptions,
    f: impl FnOnce(&Container, &mut TestVm<'_>),
) {
    let container = parse_and_compile_to_run(source, options);
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = load_and_start(&container, &mut bufs).unwrap();
    assert_stack_balanced(&vm, "after init");
    f(&container, &mut vm);
    // The closure may have run any number of rounds. Each individual round
    // is covered by the `debug_assert` at the end of `VmRunning::run_round`;
    // this catches the final state even when that assertion is compiled out.
    assert_stack_balanced(&vm, "after scenario");
}

/// Parses, compiles and loads `source`, then hands `f` a [`Session`] to drive
/// it across scans, reading and writing variables by name.
pub fn run_scans(
    source: &str,
    options: &CompilerOptions,
    f: impl FnOnce(&mut Session<'_, Fault<Reference>>),
) {
    run_compiled_scans(&parse_and_compile_to_run(source, options), f);
}

/// Loads the compiled `program` on the reference backend, then hands `f` a
/// [`Session`] to drive it across scans, as [`run_scans`] does, and returns
/// what `f` returns.
pub fn run_compiled_scans<T>(
    program: &Program<Reference>,
    f: impl FnOnce(&mut Session<'_, Fault<Reference>>) -> T,
) -> T {
    run_program::<Reference, _>(program, |running| f(&mut Session::new(running))).unwrap()
}

/// A single step in a function-block (`TON`/`CTU`/`R_TRIG`/`RS`/…) driver
/// scenario, built with [`write`], [`run`], [`expect`] and [`pulse`].
///
/// The timer/counter/edge/bistable end-to-end tests all share the same shape:
/// build a program, then drive it across several scans, writing inputs and
/// asserting outputs along the way. Each scenario is a `&[FbStep]` table
/// executed by [`drive_fb`], so every original scenario stays one `rstest`
/// `#[case]` while the driver lives in exactly one place.
#[derive(Clone, Debug)]
pub enum FbStep {
    /// Write a value to a variable (no scan runs).
    Write(&'static str, Value),
    /// Run one scan at absolute VM time `time_us` (microseconds).
    Run(u64),
    /// Assert a variable currently reads a value.
    Expect(&'static str, Value),
    /// Feed `n` rising edges on a variable: for each edge, write 1 and run a
    /// scan, then write 0 and run a scan. Scans run at `time_base + i*2` and
    /// `+1`. Edge/counter FBs are edge-triggered, so the exact time values only
    /// need to increase monotonically.
    Pulse {
        var: &'static str,
        n: u64,
        time_base: u64,
    },
}

/// A step writing `value` to the variable `name`.
pub fn write(name: &'static str, value: impl Into<Value>) -> FbStep {
    FbStep::Write(name, value.into())
}

/// A step running one scan at absolute VM time `time_us` (microseconds).
pub fn run(time_us: u64) -> FbStep {
    FbStep::Run(time_us)
}

/// A step asserting the variable `name` reads `value`; a `BOOL` reads as 1 or 0.
pub fn expect(name: &'static str, value: impl Into<Value>) -> FbStep {
    FbStep::Expect(name, value.into())
}

/// A step feeding `n` rising edges on the variable `name`, from `time_base`.
pub fn pulse(name: &'static str, n: u64, time_base: u64) -> FbStep {
    FbStep::Pulse {
        var: name,
        n,
        time_base,
    }
}

/// Compiles `source` and drives it through `steps`, executing each [`FbStep`]
/// in order.
pub fn drive_fb(source: &str, options: &CompilerOptions, steps: &[FbStep]) {
    run_scans(source, options, |session| {
        for step in steps {
            match step {
                FbStep::Write(name, value) => session.write(name, value.clone()),
                FbStep::Run(time_us) => session.scan(*time_us).unwrap(),
                FbStep::Expect(name, expected) => {
                    let actual = session.read(name);
                    assert!(
                        actual.matches(expected),
                        "`{name}`: expected {expected:?}, got {actual:?}"
                    );
                }
                FbStep::Pulse { var, n, time_base } => {
                    for i in 0..*n {
                        session.write(var, 1);
                        session.scan(time_base + i * 2).unwrap();
                        session.write(var, 0);
                        session.scan(time_base + i * 2 + 1).unwrap();
                    }
                }
            }
        }
    });
}

/// Drives a timer program one scan per row of `trace`, 100 ms apart from
/// time zero, writing `in` before each scan and checking `q` and `et` after
/// it. A failure names the cycle (the row's index).
///
/// `source` declares the BOOL `in` the timer reads as `IN`, and the BOOL `q`
/// and TIME `et` it copies `Q` and `ET` to. Each row is (`in`, expected `q`,
/// expected `et` in milliseconds), the shape of a timer's timing diagram.
pub fn assert_timer_trace(source: &str, trace: &[(bool, bool, i64)]) {
    run_scans(source, &CompilerOptions::default(), |session| {
        for (cycle, &(input, q, et)) in trace.iter().enumerate() {
            session.write("in", input);
            session.scan(cycle as u64 * 100_000).unwrap();
            assert_eq!(session.read("q"), q, "q in cycle {cycle}");
            assert_eq!(
                session.read("et"),
                time::Duration::milliseconds(et),
                "et in cycle {cycle}"
            );
        }
    });
}
