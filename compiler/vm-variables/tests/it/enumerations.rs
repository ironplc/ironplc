//! What an enumeration reads and writes as
//! (`specs/design/vm-variable-access.md` §1.2 and §1.3).

use ironplc_container::Container;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm::test_support::ManualClock;
use ironplc_vm::VmRunning;
use ironplc_vm_variables::{AccessError, Value};
use spec_test_macro::spec_test;
use std::time::Duration;

use crate::common::{var_index, variable, with_running};

const PROGRAM: &str = "
TYPE
  Colour : (Red, Green, Blue);
  Level : (Low := 1, High := 5);
  Mode : (Off := 1, Stopped := 1, Running := 2);
END_TYPE

PROGRAM main
  VAR_INPUT
    colour : Colour := Green;
    mode : Mode := Stopped;
  END_VAR
  VAR
    level : Level;
    is_blue : BOOL;
    is_high : BOOL;
  END_VAR
  is_blue := colour = Blue;
  is_high := level = High;
END_PROGRAM
";

/// Runs `test` on [`PROGRAM`], compiled with explicit member values allowed.
fn with_program(test: impl FnOnce(&Container, &mut VmRunning<'_>)) {
    with_running(
        PROGRAM,
        CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        test,
    );
}

fn name(text: &str) -> Value {
    Value::Enumerated(text.into())
}

#[spec_test(REQ_VA_vm_variables_024)]
fn enumeration_when_read_then_name_of_member_in_upper_case() {
    with_program(|container, vm| {
        assert_eq!(variable(container, "colour").read(vm), Ok(name("GREEN")));
        assert_eq!(variable(container, "level").read(vm), Ok(name("LOW")));
    });
}

#[spec_test(REQ_VA_vm_variables_024)]
fn enumeration_when_member_name_written_in_any_case_then_program_sees_member() {
    with_program(|container, vm| {
        variable(container, "colour")
            .write(vm, &name("blue"))
            .unwrap();
        variable(container, "level")
            .write(vm, &name("High"))
            .unwrap();
        vm.run_round(Duration::ZERO, &mut ManualClock::default())
            .unwrap();

        assert_eq!(variable(container, "colour").read(vm), Ok(name("BLUE")));
        assert_eq!(variable(container, "level").read(vm), Ok(name("HIGH")));
        assert_eq!(
            variable(container, "is_blue").read(vm),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            variable(container, "is_high").read(vm),
            Ok(Value::Bool(true))
        );
    });
}

#[spec_test(REQ_VA_vm_variables_024)]
fn enumeration_when_member_has_explicit_value_then_stores_that_value() {
    with_program(|container, vm| {
        variable(container, "level")
            .write(vm, &name("HIGH"))
            .unwrap();

        assert_eq!(vm.read_variable_raw(var_index(container, "level")), Ok(5));
    });
}

#[spec_test(REQ_VA_vm_variables_024)]
fn enumeration_when_name_is_not_a_member_then_out_of_range() {
    with_program(|container, vm| {
        assert_eq!(
            variable(container, "colour").write(vm, &name("Purple")),
            Err(AccessError::OutOfRange {
                variable: "colour".into(),
                declared_type: "COLOUR".into(),
            })
        );
    });
}

#[spec_test(REQ_VA_vm_variables_020)]
fn enumeration_when_string_written_then_type_mismatch() {
    with_program(|container, vm| {
        for value in [Value::String("Green".into()), Value::Bool(true)] {
            assert_eq!(
                variable(container, "colour").write(vm, &value),
                Err(AccessError::TypeMismatch {
                    variable: "colour".into(),
                    declared_type: "COLOUR".into(),
                }),
                "{value:?}"
            );
        }
    });
}

#[spec_test(REQ_VA_vm_variables_025)]
fn enumeration_when_two_members_hold_value_then_reads_first_declared() {
    with_program(|container, vm| {
        assert_eq!(variable(container, "mode").read(vm), Ok(name("OFF")));
    });
}

#[spec_test(REQ_VA_vm_variables_033)]
fn enumeration_when_holding_value_no_member_holds_then_unrepresentable() {
    with_program(|container, vm| {
        vm.write_variable_raw(var_index(container, "level"), 3)
            .unwrap();

        assert_eq!(
            variable(container, "level").read(vm),
            Err(AccessError::Unrepresentable {
                variable: "level".into()
            })
        );
    });
}

#[spec_test(REQ_VA_vm_variables_067)]
fn enumeration_members_when_explicit_values_then_names_and_stored_numbers() {
    with_program(|container, _| {
        let members: Vec<(String, i32)> = variable(container, "level")
            .enumeration_members()
            .unwrap()
            .map(|(name, number)| (name.to_string(), number))
            .collect();
        assert_eq!(
            members,
            vec![("LOW".to_string(), 1), ("HIGH".to_string(), 5)]
        );
    });
}

#[spec_test(REQ_VA_vm_variables_067)]
fn enumeration_members_when_read_then_name_is_one_a_member_has() {
    with_program(|container, running| {
        let colour = variable(container, "colour");
        let Value::Enumerated(read) = colour.read(running).unwrap() else {
            panic!("an enumeration reads as Enumerated");
        };
        let members: Vec<(&str, i32)> = colour.enumeration_members().unwrap().collect();
        assert_eq!(members, vec![("RED", 0), ("GREEN", 1), ("BLUE", 2)]);
        assert!(members.iter().any(|(name, _)| *name == read));
    });
}

#[spec_test(REQ_VA_vm_variables_068)]
fn enumeration_members_when_not_enumeration_then_none() {
    with_program(|container, _| {
        assert!(variable(container, "is_blue")
            .enumeration_members()
            .is_none());
    });
}

#[spec_test(REQ_VA_vm_variables_069)]
fn enumeration_when_member_number_written_then_holds_that_member() {
    with_program(|container, vm| {
        let level = variable(container, "level");
        level.write(vm, &Value::Int(5)).unwrap();
        assert_eq!(level.read(vm), Ok(name("HIGH")));
        let colour = variable(container, "colour");
        colour.write(vm, &Value::Int(2)).unwrap();
        assert_eq!(colour.read(vm), Ok(name("BLUE")));
    });
}

#[spec_test(REQ_VA_vm_variables_069)]
fn enumeration_when_number_no_member_holds_written_then_out_of_range_and_unchanged() {
    with_program(|container, vm| {
        let level = variable(container, "level");
        let before = level.read(vm);
        assert_eq!(
            level.write(vm, &Value::Int(2)),
            Err(AccessError::OutOfRange {
                variable: "level".into(),
                declared_type: "LEVEL".into(),
            })
        );
        assert_eq!(level.read(vm), before);
    });
}
