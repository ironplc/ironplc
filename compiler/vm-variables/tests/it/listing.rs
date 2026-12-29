//! Listing the variables (`specs/design/vm-variable-access.md` §1.1.1).

use ironplc_container::Container;
use ironplc_vm_variables::{ReadOnlyReason, VarSection, Variable, Variables};
use spec_test_macro::spec_test;

use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::compile_with;

/// Compiles `source` in a dialect that provides `__SYSTEM_UP_TIME`.
fn compile(source: &str) -> Container {
    compile_with(source, CompilerOptions::from_dialect(Dialect::Rusty))
}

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

FUNCTION double : INT
  VAR_INPUT
    inner : INT;
  END_VAR
  double := inner * 2;
END_FUNCTION

PROGRAM main
  VAR_EXTERNAL
    Limit : DINT;
    __SYSTEM_UP_TIME : TIME;
  END_VAR
  VAR_INPUT
    Speed : INT;
  END_VAR
  VAR_OUTPUT
    Done : BOOL;
  END_VAR
  VAR
    label : STRING[10];
    up : TIME;
  END_VAR
  VAR CONSTANT
    Fixed : INT := 3;
  END_VAR
  label := 'x';
  up := __SYSTEM_UP_TIME;
  Done := double(Speed) > Fixed;
END_PROGRAM
";

/// The names `vars` lists, in order.
fn names(vars: &Variables) -> Vec<String> {
    vars.iter().map(|v| v.name().to_string()).collect()
}

/// The variable `vars` lists as `name`.
fn listed<'a>(vars: &'a Variables, name: &str) -> &'a Variable {
    vars.iter()
        .find(|v| v.name() == name)
        .unwrap_or_else(|| panic!("{name} is listed"))
}

/// The names of the program variables and globals the debug section records.
fn recorded(container: &Container) -> Vec<String> {
    container
        .debug_section
        .as_ref()
        .unwrap()
        .program_variables()
        .map(|entry| entry.name.clone())
        .collect()
}

#[spec_test(REQ_VA_vm_variables_006)]
fn iter_when_program_then_lists_each_variable_find_returns() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    for variable in vars.iter() {
        let found = vars.find(variable.name()).unwrap();
        assert_eq!(found.name(), variable.name());
        assert_eq!(found.type_name(), variable.type_name());
        assert_eq!(found.value_type(), variable.value_type());
        assert_eq!(found.section(), variable.section());
        assert_eq!(found.read_only_reason(), variable.read_only_reason());
    }
    for name in recorded(&container) {
        let found = vars.find(&name).unwrap();
        assert_eq!(
            vars.iter().filter(|v| v.name() == found.name()).count(),
            1,
            "{name} is listed once"
        );
    }
    assert!(names(&vars).iter().all(|name| name != "inner"));
}

#[spec_test(REQ_VA_vm_variables_006)]
fn iter_when_names_differ_only_in_case_then_lists_the_one_find_returns() {
    let mut container = compile(PROGRAM);
    let debug = container.debug_section.as_mut().unwrap();
    let mut twin = debug.program_variable("Speed").unwrap().clone();
    twin.name = "SPEED".into();
    twin.type_name = "TWIN".into();
    debug.var_names.push(twin);
    let vars = Variables::new(&container).unwrap();

    let speeds: Vec<&Variable> = vars
        .iter()
        .filter(|v| v.name().eq_ignore_ascii_case("speed"))
        .collect();
    assert_eq!(speeds.len(), 1);
    assert_eq!(
        speeds[0].type_name(),
        vars.find("SPEED").unwrap().type_name()
    );
    assert_eq!(speeds[0].type_name(), "INT");
}

#[spec_test(REQ_VA_vm_variables_006)]
fn into_iter_when_borrowed_then_lists_as_iter() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    let by_loop: Vec<String> = (&vars).into_iter().map(|v| v.name().to_string()).collect();
    assert_eq!(by_loop, names(&vars));
}

#[spec_test(REQ_VA_vm_variables_007)]
fn iter_when_program_then_lists_in_recorded_order() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(names(&vars), recorded(&container));
}

#[spec_test(REQ_VA_vm_variables_007)]
fn iter_when_same_container_then_same_order() {
    let container = compile(PROGRAM);
    let first = Variables::new(&container).unwrap();
    let again = Variables::new(&container).unwrap();
    let recompiled = Variables::new(&compile(PROGRAM)).unwrap();

    assert_eq!(names(&first), names(&again));
    assert_eq!(names(&first), names(&recompiled));
}

#[spec_test(REQ_VA_vm_variables_008)]
fn read_only_reason_when_listed_then_reason_write_refuses_with() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(listed(&vars, "Speed").read_only_reason(), None);
    assert_eq!(listed(&vars, "Limit").read_only_reason(), None);
    assert_eq!(
        listed(&vars, "Fixed").read_only_reason(),
        Some(ReadOnlyReason::Constant)
    );
    assert_eq!(
        listed(&vars, "__SYSTEM_UP_TIME").read_only_reason(),
        Some(ReadOnlyReason::MaintainedByVm)
    );
    for variable in vars.iter() {
        assert_eq!(
            variable.read_only_reason().is_none(),
            variable.is_writable(),
            "{}",
            variable.name()
        );
    }
}

#[spec_test(REQ_VA_vm_variables_008)]
fn read_only_reason_when_container_does_not_record_then_not_recorded() {
    let mut container = compile(PROGRAM);
    container.debug_section.as_mut().unwrap().read_only_vars = None;
    let vars = Variables::new(&container).unwrap();

    assert!(vars
        .iter()
        .all(|v| v.read_only_reason() == Some(ReadOnlyReason::NotRecorded)));
}

#[spec_test(REQ_VA_vm_variables_009)]
fn section_when_listed_then_section_declared_in() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(listed(&vars, "Speed").section(), Some(VarSection::Input));
    assert_eq!(listed(&vars, "Done").section(), Some(VarSection::Output));
    assert_eq!(listed(&vars, "label").section(), Some(VarSection::Var));
    assert_eq!(listed(&vars, "Limit").section(), Some(VarSection::Global));
}

#[spec_test(REQ_VA_vm_variables_009)]
fn section_when_code_unknown_then_none() {
    let mut container = compile(PROGRAM);
    let debug = container.debug_section.as_mut().unwrap();
    debug
        .var_names
        .iter_mut()
        .find(|entry| entry.name == "Speed")
        .unwrap()
        .var_section = 200;
    let vars = Variables::new(&container).unwrap();

    assert_eq!(listed(&vars, "Speed").section(), None);
}
