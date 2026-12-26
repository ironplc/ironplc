//! A program compiled to OIP output, run in a WebAssembly runtime with stub
//! imports, against the same program run in the VM.

use core::time::Duration;

use ironplc_oip::{write, OipOptions};
use ironplc_oip_module::encoding::Encoding;
use ironplc_vm::{Clock, Vm, VmBuffers};
use ironplc_vm_variables::{Value, Variables};
use serde_json::Value as Json;
use spec_test_macro::spec_test;
use wasmi::{Caller, Engine, Linker, Memory, Module, Store, TypedFunc};

use crate::common::compile;

const CONVEYOR: &str = "
PROGRAM Conveyor
  VAR_INPUT Eye : BOOL; Gain : INT; END_VAR
  VAR_OUTPUT Run : BOOL; Count : DINT; Scaled : REAL; Done : BOOL; END_VAR
  VAR t : TON; END_VAR
  t(IN := Eye, PT := T#30ms);
  Done := t.Q;
  Run := Eye;
  IF Eye THEN Count := Count + Gain; END_IF;
  Scaled := INT_TO_REAL(Gain) * 1.5;
END_PROGRAM
CONFIGURATION Cfg
  RESOURCE Res ON PLC
    TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Line WITH Fast : Conveyor;
  END_RESOURCE
END_CONFIGURATION
";

/// Inputs before each scan: (Eye, Gain).
const SCANS: [(bool, i128); 8] = [
    (false, 0),
    (true, 2),
    (true, 2),
    (true, 3),
    (true, 3),
    (false, 3),
    (true, 1),
    (true, 1),
];

const OUTPUTS: [&str; 4] = ["Run", "Count", "Scaled", "Done"];

struct Host {
    now: i64,
    fault: Option<(i32, String)>,
}

/// The module, instantiated with stub imports.
struct Running {
    store: Store<Host>,
    memory: Memory,
    run_task: TypedFunc<i32, ()>,
}

fn instantiate(wasm: &[u8]) -> (Running, TypedFunc<(), ()>) {
    let engine = Engine::default();
    let module = Module::new(&engine, wasm).unwrap();
    let mut store = Store::new(
        &engine,
        Host {
            now: 0,
            fault: None,
        },
    );
    let mut linker = Linker::<Host>::new(&engine);
    linker
        .func_wrap("oip", "now_ns", |caller: Caller<'_, Host>| {
            caller.data().now
        })
        .unwrap();
    linker
        .func_wrap(
            "oip",
            "fault",
            |mut caller: Caller<'_, Host>, code: i32, text: i32, length: i32| {
                let memory = caller.get_export("memory").unwrap().into_memory().unwrap();
                let bytes = memory.data(&caller)[text as usize..(text + length) as usize].to_vec();
                caller.data_mut().fault = Some((code, String::from_utf8(bytes).unwrap()));
                Err::<(), _>(wasmi::Error::new("fault"))
            },
        )
        .unwrap();
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    let memory = instance.get_memory(&store, "memory").unwrap();
    let init = instance
        .get_typed_func::<(), ()>(&store, "oip_init")
        .unwrap();
    let run_task = instance
        .get_typed_func::<i32, ()>(&store, "oip_run_task")
        .unwrap();
    (
        Running {
            store,
            memory,
            run_task,
        },
        init,
    )
}

/// The manifest entry for `name`: its address and encoding.
fn place(manifest: &Json, name: &str) -> (usize, Encoding) {
    let v = manifest["variables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == name)
        .unwrap_or_else(|| panic!("{name} is not in the manifest"));
    let encoding = match v["type"].as_str().unwrap() {
        "BOOL" => Encoding::Bool,
        "INT" => Encoding::Int,
        "DINT" => Encoding::Dint,
        "REAL" => Encoding::Real,
        other => panic!("unexpected type {other}"),
    };
    (v["at"].as_u64().unwrap() as usize, encoding)
}

impl Running {
    fn set(&mut self, manifest: &Json, name: &str, value: &Value) {
        let (at, encoding) = place(manifest, name);
        let data = self.memory.data_mut(&mut self.store);
        encoding
            .encode(value, &mut data[at..at + encoding.size()])
            .unwrap();
    }

    fn get(&self, manifest: &Json, name: &str) -> Value {
        let (at, encoding) = place(manifest, name);
        encoding
            .decode(&self.memory.data(&self.store)[at..at + encoding.size()])
            .unwrap()
    }
}

struct ZeroClock;

impl Clock for ZeroClock {
    fn now(&mut self) -> Duration {
        Duration::ZERO
    }
}

/// The REAL output as the image's binary32 holds it.
fn as_image(value: Value) -> Value {
    match value {
        Value::Real(r) => Value::Real(f64::from(r as f32)),
        other => other,
    }
}

#[spec_test(REQ_OIP_oip_034)]
fn module_when_run_in_wasm_then_outputs_match_vm() {
    let compiled = compile(CONVEYOR);
    let output = write(
        &compiled.program,
        &compiled.container,
        "0.0.0",
        &OipOptions::default(),
    )
    .unwrap();
    let manifest: Json = serde_json::from_str(&output.manifest).unwrap();
    let (mut module, init) = instantiate(&output.wasm);
    init.call(&mut module.store, ()).unwrap();

    let variables = Variables::new(&compiled.container).unwrap();
    let mut bufs = VmBuffers::from_container(&compiled.container);
    let mut vm = Vm::new()
        .load(&compiled.container, &mut bufs)
        .unwrap()
        .start()
        .unwrap();

    let mut done_seen = false;
    for (scan, (eye, gain)) in SCANS.iter().enumerate() {
        let now_ns = scan as i64 * 10_000_000;
        let inputs = [("Eye", Value::Bool(*eye)), ("Gain", Value::Int(*gain))];

        for (name, value) in &inputs {
            module.set(&manifest, &format!("Line.{name}"), value);
            variables
                .find_in(0, name)
                .unwrap()
                .write(&mut vm, value)
                .unwrap();
        }
        module.store.data_mut().now = now_ns;
        module.run_task.call(&mut module.store, 0).unwrap();
        vm.run_task(0, Duration::from_nanos(now_ns as u64), &mut ZeroClock)
            .unwrap();

        for name in OUTPUTS {
            let expected = as_image(variables.find_in(0, name).unwrap().read(&vm).unwrap());
            assert_eq!(
                module.get(&manifest, &format!("Line.{name}")),
                expected,
                "{name} after scan {scan}"
            );
        }
        done_seen |= module.get(&manifest, "Line.Done") == Value::Bool(true);
    }
    // The timer ran on OIP's time: Done went TRUE once Eye had been TRUE for
    // 30 ms.
    assert!(done_seen);
}

#[spec_test(REQ_OIP_oip_034)]
fn module_when_program_loops_forever_then_faults_through_import_with_v4010() {
    let compiled = compile(
        "
PROGRAM Main
  VAR n : DINT; END_VAR
  WHILE TRUE DO n := n + 1; END_WHILE;
END_PROGRAM
",
    );
    let output = write(
        &compiled.program,
        &compiled.container,
        "0.0.0",
        &OipOptions::default(),
    )
    .unwrap();
    let (mut module, init) = instantiate(&output.wasm);
    init.call(&mut module.store, ()).unwrap();
    assert!(module.run_task.call(&mut module.store, 0).is_err());
    let (code, text) = module.store.data().fault.clone().unwrap();
    assert_eq!(code, 4010);
    assert!(text.contains("V4010"), "{text}");
}

#[spec_test(REQ_OIP_oip_031)]
fn module_when_oip_interface_called_then_returns_1() {
    let compiled = compile(CONVEYOR);
    let output = write(
        &compiled.program,
        &compiled.container,
        "0.0.0",
        &OipOptions::default(),
    )
    .unwrap();
    let engine = Engine::default();
    let module = Module::new(&engine, &output.wasm[..]).unwrap();
    let mut store = Store::new(&engine, ());
    let mut linker = Linker::<()>::new(&engine);
    linker.func_wrap("oip", "now_ns", || 0i64).unwrap();
    linker
        .func_wrap("oip", "fault", |_: i32, _: i32, _: i32| {})
        .unwrap();
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    let interface = instance
        .get_typed_func::<(), i32>(&store, "oip_interface")
        .unwrap();
    assert_eq!(interface.call(&mut store, ()).unwrap(), 1);
}

/// Writes the OIP output of the program in `$OIP_WRITE_SOURCE` to
/// `$OIP_WRITE_STEM`.wasm and .json. Used by hand to try a module in another
/// runtime; does nothing when the variables are not set.
#[test]
fn write_oip_output_for_manual_check() {
    let (Ok(source), Ok(stem)) = (
        std::env::var("OIP_WRITE_SOURCE"),
        std::env::var("OIP_WRITE_STEM"),
    ) else {
        return;
    };
    let compiled = compile(&std::fs::read_to_string(source).unwrap());
    let output = write(
        &compiled.program,
        &compiled.container,
        "0.0.0",
        &OipOptions::default(),
    )
    .unwrap();
    std::fs::write(format!("{stem}.wasm"), &output.wasm).unwrap();
    std::fs::write(format!("{stem}.json"), &output.manifest).unwrap();
}

const COUNT_TO_2000: &str = "
PROGRAM Main
  VAR i : DINT; n : DINT; END_VAR
  FOR i := 1 TO 2000 DO n := n + 1; END_FOR;
END_PROGRAM
";

/// Runs one scan of `source` written with `options`, and returns the fault
/// code it raised, if any.
fn scan_fault(source: &str, options: &OipOptions) -> Option<i32> {
    let compiled = compile(source);
    let output = write(&compiled.program, &compiled.container, "0.0.0", options).unwrap();
    let (mut module, init) = instantiate(&output.wasm);
    init.call(&mut module.store, ()).unwrap();
    let _ = module.run_task.call(&mut module.store, 0);
    module.store.data().fault.as_ref().map(|(code, _)| *code)
}

#[spec_test(REQ_OIP_oip_035)]
fn write_when_no_budget_given_then_module_scans_with_default_budget() {
    assert_eq!(OipOptions::default().fuel_per_scan, 250_000);
    // 2000 iterations fit the default budget.
    assert_eq!(scan_fault(COUNT_TO_2000, &OipOptions::default()), None);
}

#[spec_test(REQ_OIP_oip_035)]
fn write_when_budget_given_then_module_scans_with_that_budget() {
    let small = OipOptions {
        fuel_per_scan: 1000,
    };
    assert_eq!(scan_fault(COUNT_TO_2000, &small), Some(4010));
}
