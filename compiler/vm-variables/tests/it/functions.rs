//! Listing the variables of functions and function blocks, and rendering a
//! variable as text (`specs/design/vm-variable-access.md` §1.1.3 and §1.7).

use ironplc_container::debug_format::{VariableRenderer, VALUE_UNAVAILABLE};
use ironplc_container::{Container, FunctionId, VarIndex};
use ironplc_parser::options::CompilerOptions;
use ironplc_vm_variables::{VarSection, Variables};
use spec_test_macro::spec_test;

use crate::common::{compile, var_index, with_running};

const PROGRAM: &str = "
FUNCTION_BLOCK Counter
  VAR_INPUT inc : INT; END_VAR
  VAR_OUTPUT total : INT; END_VAR
  VAR last : INT; END_VAR
  total := total + inc;
  last := inc;
END_FUNCTION_BLOCK

FUNCTION double : INT
  VAR_INPUT inner : INT; END_VAR
  double := inner * 2;
END_FUNCTION

PROGRAM main
  VAR
    counter1 : Counter;
    label : STRING[10] := 'ready';
    speed : INT := 5;
  END_VAR
  counter1(inc := double(speed));
END_PROGRAM
";

/// The function id of the POU `name`.
fn function(container: &Container, name: &str) -> FunctionId {
    let debug = container.debug_section.as_ref().unwrap();
    debug
        .func_names
        .iter()
        .find(|entry| entry.name.eq_ignore_ascii_case(name))
        .expect("the POU is named")
        .function_id
}

/// The name and section of each variable `iter_function` lists.
fn listed(vars: &Variables, function: FunctionId) -> Vec<(String, Option<VarSection>)> {
    vars.iter_function(function)
        .map(|variable| (variable.name().to_string(), variable.section()))
        .collect()
}

#[spec_test(REQ_VA_vm_variables_070)]
fn iter_function_when_function_or_block_then_lists_its_own_variables_in_order() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    assert_eq!(
        listed(&vars, function(&container, "Counter")),
        [
            ("inc".to_string(), Some(VarSection::Input)),
            ("total".to_string(), Some(VarSection::Output)),
            ("last".to_string(), Some(VarSection::Var)),
        ]
    );
    assert_eq!(
        listed(&vars, function(&container, "double")),
        [
            ("inner".to_string(), Some(VarSection::Input)),
            ("double".to_string(), Some(VarSection::Output)),
        ]
    );
}

#[spec_test(REQ_VA_vm_variables_071)]
fn iter_function_when_not_a_function_with_variables_then_nothing() {
    let container = compile(PROGRAM);
    let vars = Variables::new(&container).unwrap();

    let program = container.task_table.programs[0].entry_function_id;
    assert_eq!(vars.iter_function(program).count(), 0);
    assert_eq!(vars.iter_function(FunctionId::GLOBAL_SCOPE).count(), 0);
    assert_eq!(vars.iter_function(FunctionId::new(999)).count(), 0);
}

#[spec_test(REQ_VA_vm_variables_072)]
fn render_when_any_type_then_text_of_the_renderer() {
    with_running(PROGRAM, CompilerOptions::default(), |container, vm| {
        let vars = Variables::new(container).unwrap();
        let renderer = VariableRenderer::new(container);
        for (name, text, valid) in [
            ("speed", "5", true),
            ("label", "'ready'", true),
            ("counter1", "<COUNTER>", false),
        ] {
            let rendered = vars.render(&vars.find(name).unwrap(), vm);
            assert_eq!((rendered.text.as_str(), rendered.valid), (text, valid));

            let index = var_index(container, name);
            let raw = vm.read_variable_raw(index).unwrap();
            assert_eq!(
                rendered,
                renderer.render(index.raw(), raw, vm.data_region())
            );
        }
    });
}

#[spec_test(REQ_VA_vm_variables_073)]
fn render_when_vm_has_no_slot_then_unavailable() {
    with_running(PROGRAM, CompilerOptions::default(), |container, vm| {
        let mut other = compile(PROGRAM);
        let debug = other.debug_section.as_mut().unwrap();
        debug.var_names[0].var_index = VarIndex::new(container.header.num_variables);
        let vars = Variables::new(&other).unwrap();

        let rendered = vars.render(vars.iter().next().unwrap(), vm);
        assert_eq!(rendered.text, VALUE_UNAVAILABLE);
        assert!(!rendered.valid);
    });
}
