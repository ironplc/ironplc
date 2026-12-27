//! Starting a program, running its tasks, and moving values through the
//! image, on the host.

use ironplc_oip_module::controller::{
    Controller, Instance, FAULT_BAD_PAYLOAD, FAULT_NO_SUCH_TASK, FAULT_WRITE_REFUSED,
};
use ironplc_oip_module::payload::Scope;
use ironplc_oip_module::DEFAULT_FUEL_PER_SCAN as FUEL_PER_SCAN;
use ironplc_vm_variables::Value;
use spec_test_macro::spec_test;

use crate::common::{payload, start, try_start, VecImage};

const COUNTER: &str = "
PROGRAM Main
  VAR_INPUT Eye : BOOL; Gain : INT; END_VAR
  VAR_OUTPUT Run : BOOL; Count : DINT; Scaled : INT; END_VAR
  VAR Speed : REAL := 1.5; Bias : INT := 3; END_VAR
  Run := Eye;
  Count := Count + 1;
  Scaled := Gain * 2 + Bias;
  IF Count < 0 THEN Bias := 0; END_IF;
END_PROGRAM
";

#[spec_test(REQ_OIP_oip_module_005)]
fn start_when_program_then_image_holds_initial_values() {
    let started = start(COUNTER);
    assert_eq!(started.get("Speed"), Value::Real(1.5));
    assert_eq!(started.get("Bias"), Value::Int(3));
    assert_eq!(started.get("Count"), Value::Int(0));
}

#[spec_test(REQ_OIP_oip_module_006)]
fn start_when_payload_invalid_then_bad_payload_fault() {
    let mut image = VecImage(vec![0; 16]);
    let fault = Controller::start(b"not a payload", &mut image)
        .err()
        .unwrap();
    assert_eq!(fault.code, FAULT_BAD_PAYLOAD);
}

#[spec_test(REQ_OIP_oip_module_006)]
fn start_when_container_invalid_then_bad_payload_fault() {
    let (mut bytes, _) = payload(COUNTER);
    // Corrupt the container's magic, just past the payload's 18-byte header.
    bytes[18] ^= 0xFF;
    let mut image = VecImage(vec![0; 4096]);
    let fault = Controller::start(&bytes, &mut image).err().unwrap();
    assert_eq!(fault.code, FAULT_BAD_PAYLOAD);
}

#[spec_test(REQ_OIP_oip_module_006)]
fn instance_when_faulted_then_run_task_faults_again_without_running() {
    let (bytes, _) = payload(COUNTER);
    let mut image = VecImage(vec![0; 4096]);
    let mut instance = Instance::default();
    instance.init(&bytes, &mut image).unwrap();
    let first = instance.run_task(7, 0, &mut image).unwrap_err();
    let before = image.0.clone();
    let again = instance.run_task(0, 0, &mut image).unwrap_err();
    assert_eq!(again, first);
    assert_eq!(image.0, before);
}

#[spec_test(REQ_OIP_oip_module_006)]
fn instance_when_init_faults_then_run_task_raises_same_fault() {
    let mut image = VecImage(vec![0; 16]);
    let mut instance = Instance::default();
    let fault = instance.init(b"junk", &mut image).unwrap_err();
    assert_eq!(instance.run_task(0, 0, &mut image).unwrap_err(), fault);
}

#[spec_test(REQ_OIP_oip_module_010)]
fn run_task_when_task_zero_then_one_scan_runs() {
    let mut started = start(COUNTER);
    started.run(0, 10_000_000).unwrap();
    assert_eq!(started.get("Count"), Value::Int(1));
    started.run(0, 20_000_000).unwrap();
    assert_eq!(started.get("Count"), Value::Int(2));
}

#[spec_test(REQ_OIP_oip_module_011)]
fn run_task_when_index_names_no_task_then_fault() {
    let mut started = start(COUNTER);
    assert_eq!(started.run(1, 0).unwrap_err().code, FAULT_NO_SUCH_TASK);
    let mut started = start(COUNTER);
    assert_eq!(started.run(-1, 0).unwrap_err().code, FAULT_NO_SUCH_TASK);
}

#[spec_test(REQ_OIP_oip_module_012)]
fn run_task_when_input_changed_then_written_to_vm() {
    let mut started = start(COUNTER);
    started.set("Eye", Value::Bool(true));
    started.set("Gain", Value::Int(5));
    started.run(0, 0).unwrap();
    assert_eq!(started.get("Run"), Value::Bool(true));
    assert_eq!(started.get("Scaled"), Value::Int(13));
}

#[spec_test(REQ_OIP_oip_module_012)]
fn run_task_when_variable_without_dir_changed_then_written_to_vm() {
    let mut started = start(COUNTER);
    started.set("Bias", Value::Int(100));
    started.run(0, 0).unwrap();
    assert_eq!(started.get("Scaled"), Value::Int(100));
}

#[spec_test(REQ_OIP_oip_module_012)]
fn run_task_when_output_untouched_then_program_keeps_its_value() {
    let mut started = start(COUNTER);
    for _ in 0..3 {
        started.run(0, 0).unwrap();
    }
    assert_eq!(started.get("Count"), Value::Int(3));
}

#[spec_test(REQ_OIP_oip_module_032)]
fn run_task_when_value_refused_then_write_refused_fault() {
    let source = "
PROGRAM Main
  VAR_INPUT d : DATE; END_VAR
  VAR_OUTPUT e : DATE; END_VAR
  e := d;
END_PROGRAM
";
    let mut started = start(source);
    // One day before 1970-01-01: the image holds it, the VM's DATE does not.
    started.set_bytes("d", &(-1i64).to_le_bytes());
    let fault = started.run(0, 0).unwrap_err();
    assert_eq!(fault.code, FAULT_WRITE_REFUSED);
    assert!(fault.text.contains('d'), "{}", fault.text);
}

#[spec_test(REQ_OIP_oip_module_013)]
fn run_task_when_scan_done_then_image_holds_every_variable() {
    let mut started = start(COUNTER);
    started.set("Gain", Value::Int(1));
    started.run(0, 0).unwrap();
    assert_eq!(started.get("Count"), Value::Int(1));
    assert_eq!(started.get("Scaled"), Value::Int(5));
    assert_eq!(started.get("Gain"), Value::Int(1));
}

const LOOP_FOREVER: &str = "
PROGRAM Main
  VAR n : DINT; END_VAR
  WHILE TRUE DO n := n + 1; END_WHILE;
END_PROGRAM
";

#[spec_test(REQ_OIP_oip_module_021)]
fn run_task_when_loop_never_ends_then_out_of_fuel_fault() {
    let mut started = start(LOOP_FOREVER);
    let fault = started.run(0, 0).unwrap_err();
    assert_eq!(fault.code, 4010);
    assert!(fault.text.contains("V4010"), "{}", fault.text);
}

#[spec_test(REQ_OIP_oip_module_020)]
fn start_when_started_then_fuel_is_budget_less_initialization() {
    let started = start(COUNTER);
    let left = started.controller.fuel().unwrap();
    assert!(
        left <= FUEL_PER_SCAN && left > FUEL_PER_SCAN - 1000,
        "{left}"
    );
}

#[spec_test(REQ_OIP_oip_module_020)]
fn run_task_when_each_scan_then_fuel_refilled_to_budget() {
    let source = "
PROGRAM Main
  VAR i : DINT; n : DINT; END_VAR
  FOR i := 1 TO 1000 DO n := n + 1; END_FOR;
END_PROGRAM
";
    let mut started = start(source);
    started.run(0, 0).unwrap();
    let after_first = started.controller.fuel().unwrap();
    started.run(0, 0).unwrap();
    let after_second = started.controller.fuel().unwrap();
    assert!(after_first < FUEL_PER_SCAN - 1000, "{after_first}");
    assert_eq!(after_second, after_first);
}

#[spec_test(REQ_OIP_oip_module_030)]
fn run_task_when_division_by_zero_then_code_1() {
    let source = "
PROGRAM Main
  VAR_INPUT d : INT; END_VAR
  VAR q : INT; END_VAR
  q := 10 / d;
END_PROGRAM
";
    let mut started = start(source);
    assert_eq!(started.run(0, 0).unwrap_err().code, 1);
}

#[spec_test(REQ_OIP_oip_module_030)]
fn run_task_when_index_out_of_bounds_then_code_2() {
    let source = "
PROGRAM Main
  VAR_INPUT i : INT; END_VAR
  VAR a : ARRAY[0..2] OF INT; x : INT; END_VAR
  x := a[i];
END_PROGRAM
";
    let mut started = start(source);
    started.set("i", Value::Int(9));
    assert_eq!(started.run(0, 0).unwrap_err().code, 2);
}

#[spec_test(REQ_OIP_oip_module_031)]
fn run_task_when_trap_in_named_task_then_text_names_code_message_task_and_instance() {
    let source = "
PROGRAM Spin
  VAR n : DINT; END_VAR
  WHILE TRUE DO n := n + 1; END_WHILE;
END_PROGRAM
CONFIGURATION Cfg
  RESOURCE Res ON PLC
    TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Line WITH Fast : Spin;
  END_RESOURCE
END_CONFIGURATION
";
    let mut started = start(source);
    let text = started.run(0, 0).unwrap_err().text;
    assert!(text.starts_with("V4010: "), "{text}");
    assert!(
        text.ends_with(" (task 0 Fast, instance 0, during a scan)"),
        "{text}"
    );
}

#[spec_test(REQ_OIP_oip_module_031)]
fn run_task_when_trap_in_implicit_task_then_text_gives_task_number_only() {
    // A program with no CONFIGURATION runs in an implicit task, which the
    // container records no name for.
    let mut started = start(LOOP_FOREVER);
    let text = started.run(0, 0).unwrap_err().text;
    assert!(text.starts_with("V4010: "), "{text}");
    assert!(
        text.ends_with(" (task 0, instance 0, during a scan)"),
        "{text}"
    );
}

#[spec_test(REQ_OIP_oip_module_040)]
fn run_task_when_same_inputs_at_same_times_then_same_image() {
    let run = || {
        let mut started = start(COUNTER);
        let mut images = Vec::new();
        for (scan, gain) in [(0i64, 1), (1, 7), (2, -3)] {
            started.set("Gain", Value::Int(gain));
            started.run(0, scan * 10_000_000).unwrap();
            images.push(started.image.0.clone());
        }
        images
    };
    assert_eq!(run(), run());
}

#[test]
fn try_start_when_program_valid_then_running() {
    assert!(try_start(COUNTER).is_ok());
}

#[spec_test(REQ_OIP_oip_module_052)]
fn start_when_instance_variables_and_globals_then_each_found_in_its_scope() {
    let source = "
PROGRAM Conveyor
  VAR_EXTERNAL Alarm : BOOL; END_VAR
  VAR_INPUT Eye : BOOL; END_VAR
  Alarm := Eye;
END_PROGRAM
CONFIGURATION Cfg
  RESOURCE Res ON PLC
    VAR_GLOBAL Alarm : BOOL; END_VAR
    TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Line WITH Fast : Conveyor;
  END_RESOURCE
END_CONFIGURATION
";
    let mut started = start(source);
    let scopes: Vec<_> = started
        .variables
        .iter()
        .map(|v| (v.name.as_str(), v.scope))
        .collect();
    assert!(scopes.contains(&("Eye", Scope::Instance(0))), "{scopes:?}");
    assert!(scopes.contains(&("Alarm", Scope::Global)), "{scopes:?}");
    started.set("Eye", Value::Bool(true));
    started.run(0, 0).unwrap();
    assert_eq!(started.get("Alarm"), Value::Bool(true));
}

const ENUM_AND_STRINGS: &str = "
TYPE
  Level : (Low := 1, High := 5);
END_TYPE
PROGRAM Main
  VAR_INPUT level : Level; name : STRING[4]; wide : WSTRING[3]; END_VAR
  VAR_OUTPUT is_high : BOOL; echo : STRING[4]; wecho : WSTRING[3]; END_VAR
  is_high := level = High;
  echo := name;
  wecho := wide;
END_PROGRAM
";

fn start_enum_and_strings() -> crate::common::Started {
    crate::common::start_with(
        ENUM_AND_STRINGS,
        ironplc_parser::options::CompilerOptions::from_dialect(
            ironplc_parser::options::Dialect::Iec61131_3Ed3,
        ),
    )
}

#[spec_test(REQ_OIP_oip_module_015)]
fn start_when_enumeration_then_image_holds_member_number() {
    let started = start_enum_and_strings();
    assert_eq!(started.get("level"), Value::Int(1));
}

#[spec_test(REQ_OIP_oip_module_015)]
fn run_task_when_member_number_written_then_vm_holds_that_member() {
    let mut started = start_enum_and_strings();
    started.set("level", Value::Int(5));
    started.run(0, 0).unwrap();
    assert_eq!(started.get("is_high"), Value::Bool(true));
    assert_eq!(started.get("level"), Value::Int(5));
}

#[spec_test(REQ_OIP_oip_module_032)]
fn run_task_when_number_no_member_holds_then_write_refused() {
    let mut started = start_enum_and_strings();
    started.set("level", Value::Int(2));
    assert_eq!(started.run(0, 0).unwrap_err().code, FAULT_WRITE_REFUSED);
}

#[spec_test(REQ_OIP_oip_module_012)]
fn run_task_when_strings_written_then_program_sees_them() {
    let mut started = start_enum_and_strings();
    started.set("name", Value::String("Bé".into()));
    started.set("wide", Value::String("Ωk".into()));
    started.run(0, 0).unwrap();
    assert_eq!(started.get("echo"), Value::String("Bé".into()));
    assert_eq!(started.get("wecho"), Value::String("Ωk".into()));
}

#[spec_test(REQ_OIP_oip_module_032)]
fn run_task_when_string_longer_than_capacity_then_write_refused() {
    let mut started = start_enum_and_strings();
    // Five ASCII characters fit the image's eight bytes but not STRING[4].
    started.set("name", Value::String("ABCDE".into()));
    assert_eq!(started.run(0, 0).unwrap_err().code, FAULT_WRITE_REFUSED);
}

#[spec_test(REQ_OIP_oip_module_020)]
fn run_task_when_payload_sets_budget_then_scan_gets_that_budget() {
    let source = "
PROGRAM Main
  VAR i : DINT; n : DINT; END_VAR
  FOR i := 1 TO 2000 DO n := n + 1; END_FOR;
END_PROGRAM
";
    // 2000 iterations spend more than 1000 units, and fewer than the default.
    assert!(start(source).run(0, 0).is_ok());
    let mut small = crate::common::with_fuel(1000, || start(source));
    assert_eq!(small.run(0, 0).unwrap_err().code, 4010);
}
