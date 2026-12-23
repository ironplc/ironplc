//! Spec conformance tests for a variable of a named global variable list
//! (a TwinCAT `.TcGVL`), reached through the list's name: section 6 of
//! `specs/design/variable-binding.md`.
//!
//! The list is a library of its own, as each `.TcGVL` is, and the program
//! is analyzed with it.

use std::convert::Infallible;

use ironplc_dsl::common::Library;
use ironplc_dsl::core::{FileId, Id};
use ironplc_dsl::textual::{InstancePath, ListVariable, PathHead};
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

use super::{decl, scope};
use crate::semantic_context::SemanticContext;
use crate::stages::analyze;
use crate::symbol_environment::Resolution;
use crate::test_helpers::global_variable_list;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// The list `GVL_A`: a variable and a constant, `qualified_only`.
fn list() -> Library {
    global_variable_list(
        "GVL_A",
        "{attribute 'qualified_only'}
VAR_GLOBAL
    Counter : INT := 5;
    Queue : FB_Queue;
END_VAR
VAR_GLOBAL CONSTANT
    Limit : INT := 10;
END_VAR",
        &twincat(),
    )
}

/// `source`, with the function block `FB_Queue` the list holds an instance
/// of and the structure `ST_S`, analyzed with the list.
fn analyzed(source: &str) -> (Library, SemanticContext) {
    let source = format!(
        "
TYPE ST_S : STRUCT Counter : INT; END_STRUCT; END_TYPE
FUNCTION_BLOCK FB_Queue
VAR_INPUT n : INT; END_VAR
VAR_OUTPUT total : INT; END_VAR
METHOD Clear : INT
total := 0;
END_METHOD
total := total + n;
END_FUNCTION_BLOCK
{source}"
    );
    let program = parse_program(&source, &FileId::default(), &twincat()).unwrap();
    analyze(&[&list(), &program], &twincat()).unwrap()
}

fn codes(context: &SemanticContext) -> Vec<String> {
    context
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect()
}

/// The list's variables `library` refers to, as `list.name`, in source
/// order: those of variable references, then of call paths that start at
/// one.
fn list_variables(library: &Library) -> (Vec<String>, Vec<String>) {
    #[derive(Default)]
    struct Collect(Vec<String>, Vec<String>);
    impl Visitor<Infallible> for Collect {
        type Value = ();
        fn visit_list_variable(&mut self, node: &ListVariable) -> Result<(), Infallible> {
            self.0.push(node.to_string());
            Ok(())
        }
        fn visit_instance_path(&mut self, node: &InstancePath) -> Result<(), Infallible> {
            if let PathHead::InList(in_list) = &node.head {
                self.1.push(node.to_string());
                self.0.push(in_list.to_string());
            }
            node.recurse_visit_as_reference(self)
        }
    }
    let mut collect = Collect::default();
    let _ = collect.walk(library);
    (collect.0, collect.1)
}

/// REQ-VB-analyzer-070: in an expression and as the target of an
/// assignment, `L.x` is the list's variable, whose declaration is in the
/// list's scope with the name as the list spells it.
#[spec_test(REQ_VB_analyzer_070)]
fn analyzer_spec_req_vb_070_list_name_and_variable_resolve_to_list_declaration() {
    let (library, context) = analyzed(
        "
PROGRAM main
VAR r : INT; END_VAR
gvl_a.counter := GVL_A.Counter + 1;
r := GVL_A.Limit;
END_PROGRAM",
    );

    assert!(codes(&context).is_empty(), "{:?}", context.diagnostics());
    let (variables, _) = list_variables(&library);
    assert_eq!(
        variables.len(),
        3,
        "every reference is the list's: {variables:?}"
    );
    assert!(matches!(
        context
            .symbols()
            .resolve_list_variable(&Id::from("gvl_a"), &Id::from("counter")),
        Resolution::Variable { decl: found, .. }
            if found == decl(&scope(&["GVL_A"]), "Counter")
                && found.name.original() == "Counter"
    ));
}

/// REQ-VB-analyzer-070: a method call's receiver and a function block
/// call's instance start at the list's variable.
#[spec_test(REQ_VB_analyzer_070)]
fn analyzer_spec_req_vb_070_call_paths_start_at_list_variable() {
    let (library, context) = analyzed(
        "
PROGRAM main
VAR r : INT; END_VAR
GVL_A.Queue(n := 2);
r := GVL_A.Queue.Clear();
r := GVL_A.Queue.total;
END_PROGRAM",
    );

    assert!(codes(&context).is_empty(), "{:?}", context.diagnostics());
    let (_, paths) = list_variables(&library);
    assert_eq!(paths, ["GVL_A.Queue", "GVL_A.Queue"]);
}

/// REQ-VB-analyzer-070: a function reaches the list's variable as a
/// program does.
#[spec_test(REQ_VB_analyzer_070)]
fn analyzer_spec_req_vb_070_function_reaches_list_variable() {
    let (library, context) = analyzed(
        "
FUNCTION F : INT
F := GVL_A.Counter;
END_FUNCTION",
    );

    assert!(codes(&context).is_empty(), "{:?}", context.diagnostics());
    assert_eq!(list_variables(&library).0, ["GVL_A.Counter"]);
}

/// REQ-VB-analyzer-071: a variable named like the list hides the list.
#[spec_test(REQ_VB_analyzer_071)]
fn analyzer_spec_req_vb_071_variable_named_like_list_hides_list() {
    let (library, context) = analyzed(
        "
PROGRAM main
VAR GVL_A : ST_S; r : INT; END_VAR
r := GVL_A.Counter;
END_PROGRAM",
    );

    assert!(codes(&context).is_empty(), "{:?}", context.diagnostics());
    assert!(list_variables(&library).0.is_empty());
}

/// REQ-VB-analyzer-072: a name the list does not declare is P4007, naming
/// the whole reference.
#[spec_test(REQ_VB_analyzer_072)]
fn analyzer_spec_req_vb_072_name_list_does_not_declare_is_undefined() {
    let (_, context) = analyzed(
        "
PROGRAM main
VAR r : INT; END_VAR
r := GVL_A.Missing;
END_PROGRAM",
    );

    assert_eq!(codes(&context), [Problem::VariableUndefined.code()]);
    assert!(context.diagnostics()[0]
        .described
        .contains(&"variable=GVL_A.Missing".to_owned()));
}

/// REQ-VB-analyzer-073: `L.x` has the type the list declares it with, so
/// it is checked as a variable of that type is.
#[spec_test(REQ_VB_analyzer_073)]
fn analyzer_spec_req_vb_073_list_variable_has_its_declared_type() {
    let (_, through_list) = analyzed(
        "
PROGRAM main
VAR b : BOOL; END_VAR
b := GVL_A.Counter;
END_PROGRAM",
    );
    let (_, local) = analyzed(
        "
PROGRAM main
VAR b : BOOL; Counter : INT; END_VAR
b := Counter;
END_PROGRAM",
    );

    assert!(!codes(&local).is_empty());
    assert_eq!(codes(&through_list), codes(&local));
}

/// REQ-VB-analyzer-073: a write to a variable the list declares `CONSTANT`
/// is P4064.
#[spec_test(REQ_VB_analyzer_073)]
fn analyzer_spec_req_vb_073_write_to_list_constant_is_p4064() {
    let (_, context) = analyzed(
        "
PROGRAM main
GVL_A.Limit := 3;
END_PROGRAM",
    );

    assert_eq!(codes(&context), [Problem::ConstantVariableWritten.code()]);
}

/// REQ-VB-analyzer-074: a list's variable is not reached by its name alone.
#[spec_test(REQ_VB_analyzer_074)]
fn analyzer_spec_req_vb_074_bare_name_does_not_reach_list_variable() {
    let (_, context) = analyzed(
        "
PROGRAM main
VAR r : INT; END_VAR
r := Counter;
END_PROGRAM",
    );

    assert_eq!(codes(&context), [Problem::VariableUndefined.code()]);
}
