//! Reading (`specs/design/vm-variable-access.md` §1.3).

use ironplc_container::StringRef;
use ironplc_parser::options::CompilerOptions;
use ironplc_vm::test_support::ManualClock;
use ironplc_vm::VmBuffers;
use ironplc_vm_variables::{AccessError, Value};
use spec_test_macro::spec_test;
use std::time::Duration;

use crate::common::{compile, start, storage, string_offset, variable, with_running};

const PROGRAM: &str = "
PROGRAM main
  VAR
    count : DINT;
    label : STRING[10];
    wide : WSTRING[10];
  END_VAR
  count := count + 1;
  label := 'scan';
  wide := \"wide\";
END_PROGRAM
";

#[spec_test(REQ_VA_vm_variables_030)]
fn read_when_running_or_stopped_then_reads_value() {
    let container = compile(PROGRAM);
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    let count = variable(&container, "count");
    let label = variable(&container, "label");

    vm.run_round(Duration::ZERO).unwrap();
    assert_eq!(count.read(&*vm), Ok(Value::Int(1)));
    assert_eq!(label.read(&*vm), Ok(Value::String("scan".into())));

    let stopped = vm.stop();
    assert_eq!(count.read(&stopped), Ok(Value::Int(1)));
    assert_eq!(label.read(&stopped), Ok(Value::String("scan".into())));
}

#[spec_test(REQ_VA_vm_variables_030)]
fn read_when_faulted_then_reads_value() {
    let container = compile(
        "
PROGRAM main
  VAR
    progress : DINT;
    divisor : DINT;
  END_VAR
  progress := 7;
  progress := progress / divisor;
END_PROGRAM
",
    );
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    let fault = vm.run_round(Duration::ZERO).unwrap_err();
    let faulted = vm.fault(fault);

    assert_eq!(
        variable(&container, "progress").read(&faulted),
        Ok(Value::Int(7))
    );
}

#[spec_test(REQ_VA_vm_variables_031)]
fn read_when_any_variable_then_vm_storage_unchanged() {
    with_running(PROGRAM, CompilerOptions::default(), |container, vm| {
        vm.run_round(Duration::ZERO, &mut ManualClock::default())
            .unwrap();
        let before = storage(vm);

        for name in ["count", "label", "wide"] {
            variable(container, name).read(vm).unwrap();
        }

        assert_eq!(storage(vm), before);
    });
}

#[spec_test(REQ_VA_vm_variables_032)]
fn read_when_wstring_holds_unpaired_surrogate_then_unrepresentable() {
    with_running(PROGRAM, CompilerOptions::default(), |container, vm| {
        let lone_high_surrogate = [0x41, 0x00, 0x00, 0xD8];
        vm.write_string(
            string_offset(container, "wide"),
            StringRef::wide(&lone_high_surrogate).unwrap(),
        )
        .unwrap();

        assert_eq!(
            variable(container, "wide").read(vm),
            Err(AccessError::Unrepresentable {
                variable: "wide".into()
            })
        );
    });
}
