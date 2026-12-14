//! `EN` and `ENO`, the enable input and output of a function or function
//! block, are names like any other: IEC 61131-3 does not reserve them
//! (2003, annex C). A call names them as arguments, and a declaration
//! declares them as variables.
//! See https://github.com/ironplc/ironplc/issues/2549.

use super::common::*;

/// The name and section of each variable of the first element of `library`,
/// a function block.
fn variables(library: &Library) -> Vec<(String, VariableType)> {
    let block = cast!(
        &library.elements[0],
        LibraryElementKind::FunctionBlockDeclaration
    );
    block
        .variables
        .iter()
        .map(|decl| (decl.identifier.to_string(), decl.var_type.clone()))
        .collect()
}

/// The arguments of the first statement of the first element of `library`, a
/// program whose first statement is a function block call.
fn fb_call_params(library: &Library) -> Vec<ParamAssignmentKind> {
    let program = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let stmts = cast!(&program.body, FunctionBlockBodyKind::Statements);
    cast!(&stmts.body[0], StmtKind::FbCall).params.clone()
}

#[test]
fn parse_when_function_block_declares_en_and_eno_then_input_and_output() {
    let library = parse_text(
        "FUNCTION_BLOCK COUNT
VAR_INPUT
    EN : BOOL := TRUE;
    inc : INT;
END_VAR
VAR_OUTPUT
    ENO : BOOL;
    total : INT;
END_VAR
END_FUNCTION_BLOCK",
    );

    assert_eq!(
        variables(&library),
        [
            ("EN".into(), VariableType::Input),
            ("inc".into(), VariableType::Input),
            ("ENO".into(), VariableType::Output),
            ("total".into(), VariableType::Output),
        ]
    );
}

#[test]
fn parse_when_fb_call_names_en_and_eno_then_named_input_and_output() {
    let library = parse_text(
        "PROGRAM main
VAR
    c : COUNT;
    run_it : BOOL;
    done : BOOL;
END_VAR
c(EN := run_it, inc := 5, ENO => done);
END_PROGRAM",
    );

    let params = fb_call_params(&library);

    assert_eq!(3, params.len());
    let enable = cast!(&params[0], ParamAssignmentKind::NamedInput);
    assert_eq!(Id::from("EN"), enable.name);
    let enable_out = cast!(&params[2], ParamAssignmentKind::Output);
    assert_eq!(Id::from("ENO"), enable_out.src);
    assert!(!enable_out.not);
}

#[test]
fn parse_when_function_call_names_en_and_eno_then_named_input_and_output() {
    let library = parse_text(
        "PROGRAM main
VAR
    cond : BOOL;
    b : INT;
    r : INT;
    templ : BOOL;
END_VAR
r := LIMIT(EN := cond, IN := b, MX := 5, ENO => templ);
END_PROGRAM",
    );

    let program = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    let stmts = cast!(&program.body, FunctionBlockBodyKind::Statements);
    let assignment = cast!(&stmts.body[0], StmtKind::Assignment);
    let call = cast!(&assignment.value.kind, ExprKind::Function);
    let enable = cast!(&call.param_assignment[0], ParamAssignmentKind::NamedInput);
    assert_eq!(Id::from("EN"), enable.name);
    let enable_out = cast!(&call.param_assignment[3], ParamAssignmentKind::Output);
    assert_eq!(Id::from("ENO"), enable_out.src);
}

#[rstest]
#[case::upper("EN")]
#[case::lower("en")]
#[case::mixed("Eno")]
fn parse_when_enable_name_in_expression_then_late_bound(#[case] name: &'static str) {
    let source = format!(
        "FUNCTION_BLOCK fb
VAR
    {name} : BOOL;
    a : BOOL;
END_VAR
a := {name};
END_FUNCTION_BLOCK"
    );
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default());
    assert!(library.is_ok(), "Parse failed: {:?}", library.err());
    let library = library.unwrap();

    let block = cast!(
        &library.elements[0],
        LibraryElementKind::FunctionBlockDeclaration
    );
    let stmts = cast!(&block.body, FunctionBlockBodyKind::Statements);
    let assignment = cast!(&stmts.body[0], StmtKind::Assignment);
    let late_bound = cast!(&assignment.value.kind, ExprKind::LateBound);
    assert_eq!(Id::from(name), late_bound.value);
}
