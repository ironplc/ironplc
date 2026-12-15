//! Finding a variable (`specs/design/vm-variable-access.md` §1.1).

use ironplc_vm_variables::{AccessError, ValueType, Variables};
use spec_test_macro::spec_test;

use crate::common::{compile, variable};

const PROGRAM: &str = "
CONFIGURATION config
  VAR_GLOBAL
    Limit : DINT;
  END_VAR
  RESOURCE resource1 ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM plc_task_instance WITH plc_task : main;
  END_RESOURCE
END_CONFIGURATION

TYPE
  Small : INT(-10..10);
  Colour : (Red, Green, Blue);
  Point : STRUCT
    x : INT;
  END_STRUCT;
END_TYPE

FUNCTION double : INT
  VAR_INPUT
    inner : INT;
  END_VAR
  double := inner * 2;
END_FUNCTION

PROGRAM main
  VAR_EXTERNAL
    Limit : DINT;
  END_VAR
  VAR
    Speed : INT;
    small : Small;
    label : STRING[10];
    wide : WSTRING[20];
    colour : Colour;
    day : DATE;
    point : Point;
  END_VAR
  VAR CONSTANT
    Fixed : INT := 3;
  END_VAR
  Speed := double(Fixed);
END_PROGRAM
";

#[spec_test(REQ_VA_vm_variables_001)]
fn new_when_container_without_debug_section_then_no_debug_section() {
    let mut container = compile(PROGRAM);
    container.debug_section = None;

    assert_eq!(
        Variables::new(&container).unwrap_err(),
        AccessError::NoDebugSection
    );
}

#[spec_test(REQ_VA_vm_variables_002)]
fn find_when_name_differs_in_case_then_finds_variable() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(vars.find("SPEED").unwrap().name(), "Speed");
    assert_eq!(vars.find("speed").unwrap().name(), "Speed");
}

#[spec_test(REQ_VA_vm_variables_002)]
fn find_when_global_then_finds_variable() {
    let container = compile(PROGRAM);

    assert_eq!(variable(&container, "limit").name(), "Limit");
}

#[spec_test(REQ_VA_vm_variables_003)]
fn find_when_no_variable_has_name_then_not_found() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(
        vars.find("missing").unwrap_err(),
        AccessError::NotFound {
            name: "missing".into()
        }
    );
}

#[spec_test(REQ_VA_vm_variables_003)]
fn find_when_only_function_declares_name_then_not_found() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(
        vars.find("inner").unwrap_err(),
        AccessError::NotFound {
            name: "inner".into()
        }
    );
}

#[spec_test(REQ_VA_vm_variables_004)]
fn variable_when_found_then_reports_declared_name_and_type_name() {
    let container = compile(PROGRAM);

    let speed = variable(&container, "speed");
    assert_eq!(speed.name(), "Speed");
    assert_eq!(speed.type_name(), "INT");
    assert_eq!(variable(&container, "label").type_name(), "STRING");
    assert_eq!(variable(&container, "small").type_name(), "SMALL");
}

#[spec_test(REQ_VA_vm_variables_004)]
fn is_writable_when_variable_or_constant_then_true_only_for_variable() {
    let container = compile(PROGRAM);

    assert!(variable(&container, "Speed").is_writable());
    assert!(variable(&container, "Limit").is_writable());
    assert!(!variable(&container, "Fixed").is_writable());
}

#[spec_test(REQ_VA_vm_variables_005)]
fn value_type_when_supported_then_type_it_reads_as() {
    let container = compile(PROGRAM);

    assert_eq!(
        variable(&container, "Speed").value_type(),
        Some(ValueType::Int)
    );
    assert_eq!(
        variable(&container, "Limit").value_type(),
        Some(ValueType::Dint)
    );
    assert_eq!(
        variable(&container, "small").value_type(),
        Some(ValueType::Int)
    );
    assert_eq!(
        variable(&container, "label").value_type(),
        Some(ValueType::String { capacity: 10 })
    );
    assert_eq!(
        variable(&container, "wide").value_type(),
        Some(ValueType::WString { capacity: 20 })
    );
    assert_eq!(
        variable(&container, "day").value_type(),
        Some(ValueType::Date)
    );
    assert_eq!(
        variable(&container, "colour").value_type(),
        Some(ValueType::Enumerated)
    );
}

#[spec_test(REQ_VA_vm_variables_005)]
fn value_type_when_unsupported_type_then_none() {
    let container = compile(PROGRAM);

    assert_eq!(variable(&container, "point").value_type(), None);
}
