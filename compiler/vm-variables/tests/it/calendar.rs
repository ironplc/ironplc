//! What the date and time-of-day types read and write as
//! (`specs/design/vm-variable-access.md` §1.2 and §1.3).

use ironplc_container::Container;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm::test_support::ManualClock;
use ironplc_vm::VmRunning;
use ironplc_vm_variables::{AccessError, Value};
use spec_test_macro::spec_test;
use std::time::Duration;
use time::macros::{date, datetime, time};

use crate::common::{var_index, variable, with_running};

const PROGRAM: &str = "
PROGRAM main
  VAR_INPUT
    day : DATE := D#2024-01-15;
    long_day : LDATE := LDATE#2024-01-15;
    clock_time : TIME_OF_DAY := TOD#14:30:00.250;
    long_clock_time : LTOD := LTOD#23:59:59.999;
    stamp : DATE_AND_TIME := DT#2024-01-15-14:30:00;
    long_stamp : LDT := LDT#2024-01-15-14:30:00;
  END_VAR
  VAR
    late : TIME_OF_DAY;
    beyond : LDT;
  END_VAR
  late := ADD_TOD_TIME(TOD#23:00:00, T#2h);
  beyond := ADD_LDT_LTIME(LDT#9999-12-31-23:00:00, LTIME#2d);
END_PROGRAM
";

/// Runs `test` on [`PROGRAM`] after its first scan.
fn with_program(test: impl FnOnce(&Container, &mut VmRunning<'_>)) {
    with_running(
        PROGRAM,
        CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        |container, vm| {
            vm.run_round(Duration::ZERO, &mut ManualClock::default())
                .unwrap();
            test(container, vm);
        },
    );
}

/// Asserts that every `(name, value)` in `cases` reads back as written.
fn assert_round_trips(container: &Container, vm: &mut VmRunning<'_>, cases: Vec<(&str, Value)>) {
    for (name, value) in cases {
        let var = variable(container, name);
        var.write(vm, &value).unwrap();
        assert_eq!(var.read(vm), Ok(value), "{name}");
    }
}

/// Asserts that writing each `(name, value)` in `cases` is refused as out of
/// range.
fn assert_out_of_range(container: &Container, vm: &mut VmRunning<'_>, cases: Vec<(&str, Value)>) {
    for (name, value) in cases {
        let error = variable(container, name).write(vm, &value).unwrap_err();
        assert!(
            matches!(error, AccessError::OutOfRange { .. }),
            "{name} {value:?}: {error:?}"
        );
    }
}

#[spec_test(REQ_VA_vm_variables_021)]
fn date_when_initialized_then_reads_the_day() {
    with_program(|container, vm| {
        for name in ["day", "long_day"] {
            assert_eq!(
                variable(container, name).read(vm),
                Ok(Value::Date(date!(2024 - 01 - 15))),
                "{name}"
            );
        }
    });
}

#[spec_test(REQ_VA_vm_variables_021)]
fn date_when_written_inside_range_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![
                ("day", Value::Date(date!(1970 - 01 - 01))),
                ("day", Value::Date(date!(2106 - 02 - 07))),
                ("long_day", Value::Date(date!(9999 - 12 - 31))),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_021)]
fn date_when_outside_range_then_out_of_range() {
    with_program(|container, vm| {
        assert_out_of_range(
            container,
            vm,
            vec![
                ("day", Value::Date(date!(1969 - 12 - 31))),
                ("day", Value::Date(date!(2106 - 02 - 08))),
                ("long_day", Value::Date(date!(1969 - 12 - 31))),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_022)]
fn time_of_day_when_initialized_then_reads_the_time() {
    with_program(|container, vm| {
        assert_eq!(
            variable(container, "clock_time").read(vm),
            Ok(Value::TimeOfDay(time!(14:30:00.250)))
        );
        assert_eq!(
            variable(container, "long_clock_time").read(vm),
            Ok(Value::TimeOfDay(time!(23:59:59.999)))
        );
    });
}

#[spec_test(REQ_VA_vm_variables_022)]
fn time_of_day_when_whole_milliseconds_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![
                ("clock_time", Value::TimeOfDay(time!(0:00))),
                ("clock_time", Value::TimeOfDay(time!(23:59:59.999))),
                ("long_clock_time", Value::TimeOfDay(time!(12:00:00.001))),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_022)]
fn time_of_day_when_finer_than_millisecond_then_out_of_range() {
    with_program(|container, vm| {
        assert_out_of_range(
            container,
            vm,
            vec![
                ("clock_time", Value::TimeOfDay(time!(0:00:00.000_5))),
                (
                    "long_clock_time",
                    Value::TimeOfDay(time!(0:00:00.000_000_001)),
                ),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_023)]
fn date_and_time_when_initialized_then_reads_date_and_time() {
    with_program(|container, vm| {
        for name in ["stamp", "long_stamp"] {
            assert_eq!(
                variable(container, name).read(vm),
                Ok(Value::DateAndTime(datetime!(2024-01-15 14:30))),
                "{name}"
            );
        }
    });
}

#[spec_test(REQ_VA_vm_variables_023)]
fn date_and_time_when_whole_seconds_inside_range_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![
                ("stamp", Value::DateAndTime(datetime!(1970-01-01 0:00))),
                ("stamp", Value::DateAndTime(datetime!(2106-02-07 06:28:15))),
                (
                    "long_stamp",
                    Value::DateAndTime(datetime!(9999-12-31 23:59:59)),
                ),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_023)]
fn date_and_time_when_finer_than_second_or_outside_range_then_out_of_range() {
    with_program(|container, vm| {
        assert_out_of_range(
            container,
            vm,
            vec![
                (
                    "stamp",
                    Value::DateAndTime(datetime!(2024-01-15 14:30:00.5)),
                ),
                ("stamp", Value::DateAndTime(datetime!(2106-02-07 06:28:16))),
                (
                    "long_stamp",
                    Value::DateAndTime(datetime!(1969-12-31 23:59:59)),
                ),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_026)]
fn time_of_day_when_program_computes_past_midnight_then_reads_within_the_day() {
    with_program(|container, vm| {
        assert_eq!(
            variable(container, "late").read(vm),
            Ok(Value::TimeOfDay(time!(1:00)))
        );
    });
}

#[spec_test(REQ_VA_vm_variables_026)]
fn calendar_value_when_slot_holds_more_than_its_unit_then_reads_as_clock_and_calendar_show_it() {
    with_program(|container, vm| {
        let one_day_and_a_second_in_ms = 86_401_000;
        vm.write_variable_raw(
            var_index(container, "long_clock_time"),
            one_day_and_a_second_in_ms,
        )
        .unwrap();
        assert_eq!(
            variable(container, "long_clock_time").read(vm),
            Ok(Value::TimeOfDay(time!(0:00:01)))
        );

        let a_day_less_a_second = 86_399;
        vm.write_variable_raw(var_index(container, "day"), a_day_less_a_second)
            .unwrap();
        assert_eq!(
            variable(container, "day").read(vm),
            Ok(Value::Date(date!(1970 - 01 - 01)))
        );
    });
}

#[spec_test(REQ_VA_vm_variables_033)]
fn long_calendar_value_when_after_9999_then_unrepresentable() {
    with_program(|container, vm| {
        assert_eq!(
            variable(container, "beyond").read(vm),
            Err(AccessError::Unrepresentable {
                variable: "beyond".into()
            })
        );

        vm.write_variable_raw(var_index(container, "long_day"), u64::MAX)
            .unwrap();
        assert_eq!(
            variable(container, "long_day").read(vm),
            Err(AccessError::Unrepresentable {
                variable: "long_day".into()
            })
        );
    });
}
