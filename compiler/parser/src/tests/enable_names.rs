//! `EN` and `ENO` are keywords (IEC 61131-3:2003, annex C) that name the
//! enable input and output a function or function block may declare. Where
//! they play that part, in the declaration, in the body of the block that
//! declares them and as a call's arguments, they parse as names. Anywhere
//! else they are a syntax error, unless `--allow-keywords-as-names` makes them
//! names everywhere.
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
#[case::read_input("a := EN;", "EN")]
#[case::lower_case("a := en;", "en")]
#[case::output("a := ENO;", "ENO")]
fn parse_when_block_declares_enable_then_body_names_it(
    #[case] statement: &str,
    #[case] name: &'static str,
) {
    let source = format!(
        "FUNCTION_BLOCK fb
VAR_INPUT
    EN : BOOL;
END_VAR
VAR_OUTPUT
    ENO : BOOL;
END_VAR
VAR
    a : BOOL;
END_VAR
{statement}
END_FUNCTION_BLOCK"
    );
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();

    let block = cast!(
        &library.elements[0],
        LibraryElementKind::FunctionBlockDeclaration
    );
    let stmts = cast!(&block.body, FunctionBlockBodyKind::Statements);
    let assignment = cast!(&stmts.body[0], StmtKind::Assignment);
    let late_bound = cast!(&assignment.value.kind, ExprKind::LateBound);
    assert_eq!(Id::from(name), late_bound.value);
}

/// A function block with a local variable `name`, read in its body.
fn local_enable_name(name: &str) -> String {
    format!(
        "FUNCTION_BLOCK fb
VAR
    {name} : BOOL;
    a : BOOL;
END_VAR
a := {name};
END_FUNCTION_BLOCK"
    )
}

#[rstest]
#[case::en("EN")]
#[case::eno("eno")]
fn parse_when_local_variable_named_enable_then_syntax_error(#[case] name: &str) {
    let result = parse_program(
        &local_enable_name(name),
        &FileId::default(),
        &CompilerOptions::default(),
    );

    assert_eq!("P0002", result.unwrap_err().code);
}

#[rstest]
#[case::en("EN")]
#[case::eno("eno")]
fn parse_when_local_variable_named_enable_and_keywords_as_names_then_late_bound(
    #[case] name: &'static str,
) {
    let options = CompilerOptions {
        allow_keywords_as_names: true,
        ..CompilerOptions::default()
    };

    let library = parse_program(&local_enable_name(name), &FileId::default(), &options).unwrap();

    let block = cast!(
        &library.elements[0],
        LibraryElementKind::FunctionBlockDeclaration
    );
    let stmts = cast!(&block.body, FunctionBlockBodyKind::Statements);
    let assignment = cast!(&stmts.body[0], StmtKind::Assignment);
    let late_bound = cast!(&assignment.value.kind, ExprKind::LateBound);
    assert_eq!(Id::from(name), late_bound.value);
}
