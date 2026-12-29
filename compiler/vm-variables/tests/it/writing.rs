//! Writing (`specs/design/vm-variable-access.md` §1.4).

use ironplc_container::{string_region_size, CharWidth, Container};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm::test_support::ManualClock;
use ironplc_vm::{VmBuffers, VmRunning};
use ironplc_vm_variables::{AccessError, Value, ValueType};
use spec_test_macro::spec_test;
use std::time::Duration;
use time::macros::{date, datetime, time};

use crate::common::{
    compile, compile_with, start, storage, string_offset, var_index, variable, with_running,
};

/// Declares each type of §1.2 twice: the program assigns `<name>_p`, and the
/// test writes the same value to `<name>_w` through the API.
const TWINS: &str = "
TYPE
  Level : (Low := 1, High := 5);
END_TYPE

PROGRAM main
  VAR
    b_p : BOOL; b_w : BOOL;
    si_p : SINT; si_w : SINT;
    i_p : INT; i_w : INT;
    di_p : DINT; di_w : DINT;
    li_p : LINT; li_w : LINT;
    usi_p : USINT; usi_w : USINT;
    ui_p : UINT; ui_w : UINT;
    udi_p : UDINT; udi_w : UDINT;
    uli_p : ULINT; uli_w : ULINT;
    by_p : BYTE; by_w : BYTE;
    w_p : WORD; w_w : WORD;
    dw_p : DWORD; dw_w : DWORD;
    lw_p : LWORD; lw_w : LWORD;
    r_p : REAL; r_w : REAL;
    lr_p : LREAL; lr_w : LREAL;
    t_p : TIME; t_w : TIME;
    lt_p : LTIME; lt_w : LTIME;
    s_p : STRING[10]; s_w : STRING[10];
    ws_p : WSTRING[10]; ws_w : WSTRING[10];
    d_p : DATE; d_w : DATE;
    ld_p : LDATE; ld_w : LDATE;
    tod_p : TIME_OF_DAY; tod_w : TIME_OF_DAY;
    ltod_p : LTOD; ltod_w : LTOD;
    dt_p : DATE_AND_TIME; dt_w : DATE_AND_TIME;
    ldt_p : LDT; ldt_w : LDT;
    e_p : Level; e_w : Level;
  END_VAR
  b_p := TRUE;
  si_p := -5;
  i_p := -300;
  di_p := -70000;
  li_p := -5000000000;
  usi_p := 200;
  ui_p := 60000;
  udi_p := 4000000000;
  uli_p := 18000000000000000000;
  by_p := 16#AB;
  w_p := 16#ABCD;
  dw_p := 16#89ABCDEF;
  lw_p := 16#0123456789ABCDEF;
  r_p := 1.1;
  lr_p := 1.1;
  t_p := T#-1.5s;
  lt_p := LTIME#2h;
  s_p := 'Hello';
  ws_p := \"Wörld等\";
  d_p := D#2099-12-31;
  ld_p := LDATE#2024-01-15;
  tod_p := TOD#23:59:59.999;
  ltod_p := LTOD#14:30:00;
  dt_p := DT#2099-12-31-23:59:59;
  ldt_p := LDT#2024-01-15-14:30:00;
  e_p := High;
END_PROGRAM
";

/// The value the program assigns to each `<name>_p` of [`TWINS`].
fn twin_values() -> Vec<(&'static str, Value)> {
    vec![
        ("b", Value::Bool(true)),
        ("si", Value::Int(-5)),
        ("i", Value::Int(-300)),
        ("di", Value::Int(-70_000)),
        ("li", Value::Int(-5_000_000_000)),
        ("usi", Value::Int(200)),
        ("ui", Value::Int(60_000)),
        ("udi", Value::Int(4_000_000_000)),
        ("uli", Value::Int(18_000_000_000_000_000_000)),
        ("by", Value::Bits(0xAB)),
        ("w", Value::Bits(0xABCD)),
        ("dw", Value::Bits(0x89AB_CDEF)),
        ("lw", Value::Bits(0x0123_4567_89AB_CDEF)),
        ("r", Value::Real(1.1)),
        ("lr", Value::Real(1.1)),
        ("t", Value::Duration(-1_500_000_000)),
        ("lt", Value::Duration(7_200_000_000_000)),
        ("s", Value::String("Hello".into())),
        ("ws", Value::String("Wörld等".into())),
        ("d", Value::Date(date!(2099 - 12 - 31))),
        ("ld", Value::Date(date!(2024 - 01 - 15))),
        ("tod", Value::TimeOfDay(time!(23:59:59.999))),
        ("ltod", Value::TimeOfDay(time!(14:30))),
        ("dt", Value::DateAndTime(datetime!(2099-12-31 23:59:59))),
        ("ldt", Value::DateAndTime(datetime!(2024-01-15 14:30))),
        ("e", Value::Enumerated("High".into())),
    ]
}

/// The bytes the VM stores for the variable `name`: its slot, or for a
/// string its header and content in the data region.
fn stored_bytes(container: &Container, vm: &VmRunning<'_>, name: &str) -> Vec<u8> {
    let char_width = match variable(container, name).value_type() {
        Some(ValueType::String { capacity }) => Some((capacity, CharWidth::Narrow)),
        Some(ValueType::WString { capacity }) => Some((capacity, CharWidth::Wide)),
        _ => None,
    };
    match char_width {
        Some((capacity, width)) => {
            let start = string_offset(container, name) as usize;
            let end = start + string_region_size(capacity, width) as usize;
            vm.data_region()[start..end].to_vec()
        }
        None => vm
            .read_variable_raw(var_index(container, name))
            .unwrap()
            .to_le_bytes()
            .to_vec(),
    }
}

#[spec_test(REQ_VA_vm_variables_040)]
fn write_when_running_then_later_scans_see_value_and_init_does_not_overwrite_it() {
    let container = compile(
        "
PROGRAM main
  VAR_INPUT
    setpoint : INT := 5;
  END_VAR
  VAR
    seen : INT;
  END_VAR
  seen := setpoint;
END_PROGRAM
",
    );
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    let setpoint = variable(&container, "setpoint");
    assert_eq!(setpoint.read(&*vm), Ok(Value::Int(5)));

    setpoint.write(&mut vm, &Value::Int(9)).unwrap();
    vm.run_round(Duration::ZERO).unwrap();
    vm.run_round(Duration::from_micros(100_000)).unwrap();

    assert_eq!(setpoint.read(&*vm), Ok(Value::Int(9)));
    assert_eq!(variable(&container, "seen").read(&*vm), Ok(Value::Int(9)));
}

#[spec_test(REQ_VA_vm_variables_041)]
fn write_when_refused_then_vm_storage_unchanged() {
    let source = "
PROGRAM main
  VAR
    count : SINT;
    label : STRING[4];
    wide : WSTRING[4];
    flag : BOOL;
    day : DATE;
  END_VAR
  VAR CONSTANT
    limit : INT := 3;
  END_VAR
  count := 1;
  label := 'ab';
  wide := \"cd\";
END_PROGRAM
";
    with_running(source, CompilerOptions::default(), |container, vm| {
        vm.run_round(Duration::ZERO, &mut ManualClock::default())
            .unwrap();
        let before = storage(vm);

        for (name, value) in [
            ("limit", Value::Int(4)),
            ("day", Value::Int(0)),
            ("flag", Value::Int(1)),
            ("count", Value::Int(1000)),
            ("label", Value::String("a等".into())),
            ("label", Value::String("abcde".into())),
            ("wide", Value::String("abcde".into())),
        ] {
            let result = variable(container, name).write(vm, &value);
            assert!(result.is_err(), "{name} {value:?}");
            assert_eq!(storage(vm), before, "{name} {value:?}");
        }
    });
}

#[spec_test(REQ_VA_vm_variables_042)]
fn write_when_value_written_then_storage_same_as_program_assignment() {
    with_running(
        TWINS,
        CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        |container, vm| {
            vm.run_round(Duration::ZERO, &mut ManualClock::default())
                .unwrap();

            for (name, value) in twin_values() {
                let assigned = format!("{name}_p");
                let written = format!("{name}_w");
                variable(container, &written).write(vm, &value).unwrap();

                assert_eq!(
                    stored_bytes(container, vm, &written),
                    stored_bytes(container, vm, &assigned),
                    "{name}"
                );
                assert_eq!(
                    variable(container, &written).read(vm),
                    variable(container, &assigned).read(vm),
                    "{name}"
                );
            }
        },
    );
}

#[spec_test(REQ_VA_vm_variables_043)]
fn write_when_string_longer_than_capacity_then_too_long_and_not_cut() {
    let source = "
PROGRAM main
  VAR
    cmd : STRING[10];
    wide : WSTRING[3];
  END_VAR
END_PROGRAM
";
    with_running(source, CompilerOptions::default(), |container, vm| {
        let cmd = variable(container, "cmd");
        assert_eq!(
            cmd.write(vm, &Value::String("START_THE_MOTOR".into())),
            Err(AccessError::TooLong {
                variable: "cmd".into(),
                capacity: 10,
                length: 15
            })
        );
        assert_eq!(cmd.read(vm), Ok(Value::String(String::new())));
        assert_eq!(
            variable(container, "wide").write(vm, &Value::String("等等等等".into())),
            Err(AccessError::TooLong {
                variable: "wide".into(),
                capacity: 3,
                length: 4
            })
        );

        cmd.write(vm, &Value::String("0123456789".into())).unwrap();
        assert_eq!(cmd.read(vm), Ok(Value::String("0123456789".into())));
    });
}

#[spec_test(REQ_VA_vm_variables_044)]
fn write_when_handle_from_container_with_other_string_then_container_mismatch() {
    let declaring = |declaration: &str| {
        compile_with(
            &format!("PROGRAM main\n  VAR\n    s : {declaration};\n  END_VAR\nEND_PROGRAM\n"),
            CompilerOptions::default(),
        )
    };
    let original = declaring("STRING[10]");
    let handle = variable(&original, "s");

    for other in ["STRING[20]", "WSTRING[10]"] {
        let container = declaring(other);
        assert_eq!(
            string_offset(&container, "s"),
            string_offset(&original, "s")
        );
        let mut bufs = VmBuffers::from_container(&container);
        let mut vm = start(&container, &mut bufs);
        let before = storage(&*vm);

        assert_eq!(
            handle.write(&mut vm, &Value::String("abc".into())),
            Err(AccessError::ContainerMismatch {
                variable: "s".into()
            }),
            "{other}"
        );
        assert_eq!(storage(&*vm), before, "{other}");
    }
}
