//! Finding a program variable within one program instance
//! (`specs/design/vm-variable-access.md` §1.1.2).
//!
//! The compiler runs one program instance (issue 1613), so the containers
//! with two are the compiled one with its task table split in two, the way a
//! container with two instances of one program lays them out: each
//! instance's variables in its own range, under the same names.

use ironplc_container::debug_section::var_section;
use ironplc_container::{Container, InstanceId, VarIndex};
use ironplc_vm::VmBuffers;
use ironplc_vm_variables::{AccessError, Value, Variable, Variables};
use spec_test_macro::spec_test;

use crate::common::{compile, start, var_index};

pub const PROGRAM: &str = "
CONFIGURATION Plant
  VAR_GLOBAL
    Gain : DINT := 7;
  END_VAR
  RESOURCE resource1 ON PLC
    TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Line WITH Fast : Sorter;
  END_RESOURCE
END_CONFIGURATION

FUNCTION double : DINT
  VAR_INPUT
    inner : DINT;
  END_VAR
  double := inner * 2;
END_FUNCTION

PROGRAM Sorter
  VAR_EXTERNAL
    Gain : DINT;
  END_VAR
  VAR_INPUT
    Eye : BOOL;
  END_VAR
  VAR_OUTPUT
    Belt : BOOL;
  END_VAR
  VAR
    Count : DINT := 1;
    Other_Eye : BOOL := TRUE;
    Other_Count : DINT := 2;
  END_VAR
  Belt := Eye OR Other_Eye;
  Count := double(Gain);
  Other_Count := Count + 1;
END_PROGRAM
";

/// The program variables of `PROGRAM`, in the order it declares them.
const DECLARED: [&str; 5] = ["Eye", "Belt", "Count", "Other_Eye", "Other_Count"];

/// The names `variables` yields, in order.
fn names<'a>(variables: impl Iterator<Item = &'a Variable>) -> Vec<String> {
    variables.map(|v| v.name().to_string()).collect()
}

/// The slot of the variable `name`, whichever POU declares it.
fn slot(container: &Container, name: &str) -> VarIndex {
    container
        .debug_section
        .as_ref()
        .and_then(|debug| debug.var_names.iter().find(|entry| entry.name == name))
        .expect("the source declares the variable")
        .var_index
}

/// Whether `slot` is in the variable range of the container's first program
/// instance.
fn in_first_instance(container: &Container, slot: VarIndex) -> bool {
    let instance = &container.task_table.programs[0];
    (instance.var_table_offset..instance.var_table_offset + instance.var_table_count)
        .contains(&slot.raw())
}

/// `container` with two program instances: the first holds the slots before
/// `Other_Eye`, the second the rest, with `Other_Eye` and `Other_Count`
/// renamed `Eye` and `Count`. Each instance then has an `Eye` and a `Count`,
/// in its own range, and only the first has `Belt`.
pub fn two_instances(container: &Container) -> Container {
    let slot_of = |name| var_index(container, name).raw();
    let split = slot_of("Other_Eye");
    assert!(slot_of("Eye") < split);
    assert!(slot_of("Belt") < split);
    assert!(slot_of("Count") < split);
    assert!(slot_of("Other_Count") > split);

    let mut two = container.clone();
    let debug = two.debug_section.as_mut().unwrap();
    debug
        .var_names
        .iter_mut()
        .find(|entry| entry.name == "Other_Eye")
        .unwrap()
        .name = "Eye".into();
    debug
        .var_names
        .iter_mut()
        .find(|entry| entry.name == "Other_Count")
        .unwrap()
        .name = "Count".into();
    let first = two.task_table.programs[0].clone();
    let mut second = first.clone();
    second.instance_id = InstanceId::new(1);
    second.var_table_offset = split;
    second.var_table_count = first.var_table_count - split;
    two.task_table.programs[0].var_table_count = split - first.var_table_offset;
    two.task_table.programs.push(second);
    two
}

#[spec_test(REQ_VA_vm_variables_061)]
fn find_in_when_name_differs_in_case_then_finds_instance_variable() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(vars.find_in(0, "EYE").unwrap().name(), "Eye");
    assert_eq!(
        vars.find_in(0, "other_count").unwrap().name(),
        "Other_Count"
    );
}

#[spec_test(REQ_VA_vm_variables_061)]
fn find_in_when_two_instances_declare_name_then_finds_each_instance_own() {
    let container = compile(PROGRAM);
    let two = two_instances(&container);
    let vars = Variables::new(&two).unwrap();
    // The split changes only the debug names and the task table, so the VM
    // runs the compiled container, whose slots are the same.
    let mut bufs = VmBuffers::from_container(&container);
    let running = start(&container, &mut bufs);
    let vm = &*running;

    assert_eq!(
        vars.find_in(0, "Eye").unwrap().read(vm),
        Ok(Value::Bool(false))
    );
    assert_eq!(
        vars.find_in(1, "eye").unwrap().read(vm),
        Ok(Value::Bool(true))
    );
    assert_eq!(
        vars.find_in(0, "Count").unwrap().read(vm),
        Ok(Value::Int(1))
    );
    assert_eq!(
        vars.find_in(1, "COUNT").unwrap().read(vm),
        Ok(Value::Int(2))
    );
    // `find` still returns the first of a name in the whole container.
    assert_eq!(vars.find("Count").unwrap().read(vm), Ok(Value::Int(1)));
}

#[spec_test(REQ_VA_vm_variables_062)]
fn find_in_when_name_only_global_has_then_not_found() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert!(in_first_instance(&container, var_index(&container, "Gain")));
    assert_eq!(vars.find("Gain").unwrap().name(), "Gain");
    assert_eq!(
        vars.find_in(0, "Gain").unwrap_err(),
        AccessError::NotFound {
            name: "Gain".into()
        }
    );
}

#[spec_test(REQ_VA_vm_variables_063)]
fn find_in_when_instance_not_in_task_table_then_not_found() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(container.task_table.programs.len(), 1);
    assert_eq!(
        vars.find_in(1, "Eye").unwrap_err(),
        AccessError::NotFound { name: "Eye".into() }
    );
    assert_eq!(
        vars.find_in(usize::MAX, "Eye").unwrap_err(),
        AccessError::NotFound { name: "Eye".into() }
    );
}

#[spec_test(REQ_VA_vm_variables_063)]
fn find_in_when_no_program_variable_has_name_then_not_found() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(
        vars.find_in(0, "missing").unwrap_err(),
        AccessError::NotFound {
            name: "missing".into()
        }
    );
    assert!(in_first_instance(&container, slot(&container, "inner")));
    assert_eq!(
        vars.find_in(0, "inner").unwrap_err(),
        AccessError::NotFound {
            name: "inner".into()
        }
    );
}

#[spec_test(REQ_VA_vm_variables_063)]
fn find_in_when_only_other_instance_declares_name_then_not_found() {
    let two = two_instances(&compile(PROGRAM));
    let vars = Variables::new(&two).unwrap();

    assert_eq!(vars.find_in(0, "Belt").unwrap().name(), "Belt");
    assert_eq!(
        vars.find_in(1, "Belt").unwrap_err(),
        AccessError::NotFound {
            name: "Belt".into()
        }
    );
}

#[spec_test(REQ_VA_vm_variables_064)]
fn iter_in_when_instance_then_lists_each_variable_find_in_returns() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert!(vars.iter_in(0).all(
        |listed| vars
            .find_in(0, listed.name())
            .is_ok_and(|found| found.name() == listed.name()
                && found.type_name() == listed.type_name()
                && found.section() == listed.section())
    ));
    assert!(DECLARED
        .iter()
        .all(|name| vars.iter_in(0).filter(|v| v.name() == *name).count() == 1));
    assert!(names(vars.iter_in(0))
        .iter()
        .all(|name| name != "Gain" && name != "inner"));
}

#[spec_test(REQ_VA_vm_variables_064)]
fn iter_in_when_names_differ_only_in_case_then_lists_the_one_find_in_returns() {
    let mut container = compile(PROGRAM);
    let debug = container.debug_section.as_mut().unwrap();
    let mut twin = debug.program_variable("Eye").unwrap().clone();
    twin.name = "EYE".into();
    twin.type_name = "TWIN".into();
    debug.var_names.push(twin);
    let vars = Variables::new(&container).unwrap();

    let eyes: Vec<&str> = vars
        .iter_in(0)
        .filter(|v| v.name().eq_ignore_ascii_case("eye"))
        .map(|v| v.type_name())
        .collect();
    assert_eq!(eyes, vec!["BOOL"]);
    assert_eq!(vars.find_in(0, "EYE").unwrap().type_name(), "BOOL");
}

#[spec_test(REQ_VA_vm_variables_064)]
fn iter_in_when_two_instances_then_lists_each_instance_own() {
    let two = two_instances(&compile(PROGRAM));
    let vars = Variables::new(&two).unwrap();

    assert_eq!(names(vars.iter_in(0)), vec!["Eye", "Belt", "Count"]);
    assert_eq!(names(vars.iter_in(1)), vec!["Eye", "Count"]);
    // `iter` still lists the first of a name in the whole container.
    assert_eq!(names(vars.iter()), vec!["Gain", "Eye", "Belt", "Count"]);
}

#[spec_test(REQ_VA_vm_variables_065)]
fn iter_in_when_instance_then_lists_in_recorded_order() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();
    let recorded: Vec<String> = container
        .debug_section
        .as_ref()
        .unwrap()
        .program_variables()
        .filter(|entry| entry.var_section != var_section::VAR_GLOBAL)
        .map(|entry| entry.name.clone())
        .collect();

    assert_eq!(names(vars.iter_in(0)), recorded);
    assert_eq!(names(vars.iter_in(0)), DECLARED);
}

#[spec_test(REQ_VA_vm_variables_066)]
fn iter_in_when_instance_not_in_task_table_then_yields_nothing() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(container.task_table.programs.len(), 1);
    assert_eq!(vars.iter_in(0).count(), DECLARED.len());
    assert_eq!(vars.iter_in(1).count(), 0);
    assert_eq!(vars.iter_in(usize::MAX).count(), 0);
}
