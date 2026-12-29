//! Tests of lowering inputs declared `R_EDGE` or `F_EDGE`
//! (`specs/design/lowered-program.md`, "Edge inputs"): the trigger field
//! each instance holds, the statements that run the triggers, and what a
//! read of an edge input reads.

use ironplc_ir::lowered::{
    Field, FirstCall, Retention, Section, StandardFunctionBlock, Stmt, TypeKind,
};

use crate::test_support::{declared, lower_whole, pou};
use crate::PartialProgram;

/// One task running the instance `inst` of the program `main`.
const CONFIGURATION: &str = "
CONFIGURATION config
  RESOURCE res ON PLC
    TASK t(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM inst WITH t : main;
  END_RESOURCE
END_CONFIGURATION
";

/// A block with a rising and a falling edge input around an input that is
/// not one, and a program that calls it and reads the rising one back.
const EDGES: &str = "
FUNCTION_BLOCK Edges
  VAR_INPUT r : BOOL R_EDGE; v : INT; END_VAR
  VAR_INPUT RETAIN f : BOOL F_EDGE; END_VAR
  VAR_OUTPUT q : BOOL; END_VAR
  q := r AND NOT f;
END_FUNCTION_BLOCK
PROGRAM main
  VAR e : Edges; x : BOOL; raw : BOOL; END_VAR
  e(r := x, f := x);
  raw := e.r;
END_PROGRAM
";

fn whole(source: &str) -> PartialProgram {
    lower_whole(&format!("{source}{CONFIGURATION}"))
}

/// The fields of the instance of the body of the POU `name`.
fn fields(program: &PartialProgram, name: &str) -> Vec<Field> {
    let this = program
        .parts(pou(program, name))
        .and_then(|parts| parts.instance)
        .unwrap_or_else(|| panic!("{name} has no instance"));
    let ty = program.variables().get(this).unwrap().ty();
    let (instance, _) = program.types().reference(ty).unwrap();
    program.types().fields(instance).unwrap().to_vec()
}

/// The text of what the top-level statement at `index` of the body of the
/// POU `name` lowered to, one statement a line.
fn statement(program: &PartialProgram, name: &str, index: usize) -> Vec<String> {
    program
        .statement(pou(program, name), index)
        .expect("the body has the statement")
        .expect("the statement lowers")
        .iter()
        .map(Stmt::to_string)
        .collect()
}

/// REQ-LOW-lowering-222: each edge input's trigger is a field of the
/// block's instance, which the block's declarations give right after the
/// input's own.
#[test]
fn declarations_when_edge_inputs_then_trigger_follows_its_input() {
    let program = whole(EDGES);

    assert_eq!(
        declared(&program, "Edges"),
        [
            "field r",
            "field r.R_TRIG",
            "field v",
            "field f",
            "field f.F_TRIG",
            "field q",
        ]
    );
}

/// REQ-LOW-lowering-222, REQ-LOW-lowering-028: the trigger field is an
/// `Internal` instance of the standard `R_TRIG` or `F_TRIG`, with the span
/// and retention of its input.
#[test]
fn fields_when_edge_inputs_then_internal_standard_trigger_as_input_is() {
    let program = whole(EDGES);
    let fields = fields(&program, "Edges");

    let trigger = |name: &str| {
        let field = fields
            .iter()
            .find(|field| field.name.to_string() == name)
            .unwrap_or_else(|| panic!("no field {name}"));
        let Some(TypeKind::FunctionBlock { body, .. }) = program.types().kind(field.ty) else {
            panic!("{name} is not a function block");
        };
        (
            field.section,
            program.standard_block(*body),
            field.retention,
            field.name.span(),
        )
    };
    let span_of = |name: &str| {
        fields
            .iter()
            .find(|field| field.name.to_string() == name)
            .unwrap()
            .name
            .span()
    };

    assert_eq!(
        trigger("r.R_TRIG"),
        (
            Some(Section::Internal),
            Some(StandardFunctionBlock::RTrig),
            Retention::None,
            span_of("r"),
        )
    );
    assert_eq!(
        trigger("f.F_TRIG"),
        (
            Some(Section::Internal),
            Some(StandardFunctionBlock::FTrig(FirstCall::Edge)),
            Retention::Retain,
            span_of("f"),
        )
    );
}

/// REQ-LOW-lowering-223: the body's statements begin, for each edge input
/// in declaration order, with its store in the trigger's `CLK` and the
/// trigger's call, before the body's own statements.
#[test]
fn statements_when_edge_inputs_then_triggers_run_first() {
    let program = whole(EDGES);

    assert_eq!(
        statement(&program, "Edges", 0),
        ["assign v0^.f4.f0 (read bool v0^.f0)", "fb-call v0^.f4 pou2"]
    );
    assert_eq!(
        statement(&program, "Edges", 1),
        ["assign v0^.f5.f0 (read bool v0^.f2)", "fb-call v0^.f5 pou3"]
    );
}

/// REQ-LOW-lowering-224: a read of an edge input in its body reads the
/// trigger's `Q`; a caller's read of it reads the input, the value passed.
#[test]
fn read_when_edge_input_then_body_reads_q_and_caller_reads_input() {
    let program = whole(EDGES);

    assert_eq!(
        statement(&program, "Edges", 2),
        ["assign v0^.f3 (bool_and bool (read bool v0^.f4.f1) (bool_not bool (read bool v0^.f5.f1)))"]
    );
    assert_eq!(
        statement(&program, "main", 1),
        ["assign v1^.f2 (read bool v1^.f0.f0)"]
    );
}

/// REQ-LOW-lowering-222: a program's edge input has its trigger in the
/// program's instance, run at the head of the program's body.
#[test]
fn statements_when_program_edge_input_then_trigger_runs_first() {
    let program = whole(
        "
PROGRAM main
  VAR_INPUT x : BOOL R_EDGE; END_VAR
  VAR_OUTPUT q : BOOL; END_VAR
  q := x;
END_PROGRAM
",
    );

    assert_eq!(
        declared(&program, "main"),
        ["field x", "field x.R_TRIG", "field q"]
    );
    assert_eq!(
        statement(&program, "main", 0),
        ["assign v0^.f2.f0 (read bool v0^.f0)", "fb-call v0^.f2 pou1"]
    );
    assert_eq!(
        statement(&program, "main", 1),
        ["assign v0^.f1 (read bool v0^.f2.f1)"]
    );
}

/// The trimmed source line at which each diagnostic of lowering `source`
/// whole starts, sorted; each is P9999, a construct not lowered yet.
fn unsupported(source: &str) -> Vec<String> {
    let diagnostics = lower_whole(source)
        .into_program()
        .expect_err("the program does not lower whole");
    let mut lines: Vec<String> = diagnostics
        .iter()
        .map(|diagnostic| {
            assert_eq!(diagnostic.code, "P9999");
            let start = diagnostic.primary.location.start;
            let line_start = source[..start].rfind('\n').map_or(0, |at| at + 1);
            let line_end = source[start..]
                .find('\n')
                .map_or(source.len(), |at| start + at);
            source[line_start..line_end].trim().to_string()
        })
        .collect();
    lines.sort_unstable();
    lines
}

/// REQ-LOW-lowering-224: a statement that writes an edge input or takes a
/// reference to it, and a method that names one, are not lowered yet.
#[test]
fn lower_program_when_edge_input_written_referred_to_or_in_method_then_unsupported() {
    let source = format!(
        "
FUNCTION_BLOCK Edges
  VAR_INPUT r : BOOL R_EDGE; END_VAR
  VAR p : REF_TO BOOL; t : BOOL; END_VAR
  METHOD Peek : BOOL
    Peek := r;
  END_METHOD
  r := TRUE;
  p := REF(r);
  t := r;
END_FUNCTION_BLOCK
PROGRAM main
  VAR e : Edges; seen : BOOL; END_VAR
  e(r := TRUE);
  seen := e.Peek();
END_PROGRAM
{CONFIGURATION}"
    );

    assert_eq!(
        unsupported(&source),
        ["Peek := r;", "p := REF(r);", "r := TRUE;"]
    );
}

/// A block with a rising edge input, and a block that extends it with a
/// falling edge input of its own and reads both, called by a program.
const DERIVED: &str = "
FUNCTION_BLOCK Base
  VAR_INPUT r : BOOL R_EDGE; END_VAR
  VAR_OUTPUT q : BOOL; END_VAR
  q := r;
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Base
  VAR_INPUT f : BOOL F_EDGE; END_VAR
  VAR_OUTPUT d : BOOL; END_VAR
  d := r AND f;
END_FUNCTION_BLOCK
PROGRAM main
  VAR b : Derived; x : BOOL; END_VAR
  b(r := x, f := x);
END_PROGRAM
";

/// REQ-LOW-lowering-225: the body of a block that extends another begins
/// with the trigger of the edge input it inherits, then that of its own,
/// and reads the inherited input as its trigger's `Q`; the trigger is the
/// base's field, which the block inherits and does not declare again.
#[test]
fn statements_when_block_inherits_edge_input_then_its_trigger_runs_first() {
    let program = whole(DERIVED);

    assert_eq!(
        declared(&program, "Derived"),
        ["field f", "field f.F_TRIG", "field d"]
    );
    assert_eq!(
        statement(&program, "Derived", 0),
        ["assign v1^.f2.f0 (read bool v1^.f0)", "fb-call v1^.f2 pou3"]
    );
    assert_eq!(
        statement(&program, "Derived", 1),
        ["assign v1^.f5.f0 (read bool v1^.f3)", "fb-call v1^.f5 pou4"]
    );
    assert_eq!(
        statement(&program, "Derived", 2),
        ["assign v1^.f4 (bool_and bool (read bool v1^.f2.f1) (read bool v1^.f5.f1))"]
    );
}

/// REQ-LOW-lowering-225: a block that extends another writes an inherited
/// edge input, takes a reference to it or names it in a method only as it
/// does its own, which is not lowered yet (REQ-LOW-lowering-224).
#[test]
fn lower_program_when_inherited_edge_input_written_referred_to_or_in_method_then_unsupported() {
    let source = format!(
        "
FUNCTION_BLOCK Base
  VAR_INPUT r : BOOL R_EDGE; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Base
  VAR p : REF_TO BOOL; t : BOOL; END_VAR
  METHOD Peek : BOOL
    Peek := r;
  END_METHOD
  r := TRUE;
  p := REF(r);
  t := r;
END_FUNCTION_BLOCK
PROGRAM main
  VAR d : Derived; seen : BOOL; END_VAR
  d(r := TRUE);
  seen := d.Peek();
END_PROGRAM
{CONFIGURATION}"
    );

    assert_eq!(
        unsupported(&source),
        ["Peek := r;", "p := REF(r);", "r := TRUE;"]
    );
}
