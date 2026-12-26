//! An element of an array as the control variable of a `FOR` loop
//! (`FOR o[1] := ...`). The grammar recognizes it in every dialect; the
//! analyzer enforces `--allow-array-element-for-control`.

use super::common::*;

/// The control variable of the `FOR` loop that is the only statement of a
/// program whose loop header is `header`.
fn control(header: &str) -> SymbolicVariableKind {
    let source = format!(
        "
PROGRAM main
{header} DO
    n := n + 1;
END_FOR;
END_PROGRAM"
    );
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    let program = library
        .elements
        .iter()
        .find_map(|e| match e {
            LibraryElementKind::ProgramDeclaration(program) => Some(program),
            _ => None,
        })
        .unwrap();
    let body = &cast!(&program.body, FunctionBlockBodyKind::Statements).body;
    cast!(&body[0], StmtKind::For).control.clone()
}

#[test]
fn parse_when_for_control_is_identifier_then_named() {
    let control = control("FOR i := 0 TO 3");
    assert_eq!(
        cast!(control, SymbolicVariableKind::Named).name,
        Id::from("i")
    );
}

#[test]
fn parse_when_for_control_is_array_element_then_array_of_named() {
    let control = control("FOR offset[1] := 0 TO 3");
    let element = cast!(control, SymbolicVariableKind::Array);
    assert_eq!(
        cast!(*element.subscripted_variable, SymbolicVariableKind::Named).name,
        Id::from("offset")
    );
    assert_eq!(element.subscripts.len(), 1);
}

#[test]
fn parse_when_for_control_is_two_dimensional_element_then_two_subscripts() {
    let control = control("FOR m[1, 2] := 0 TO 3");
    let element = cast!(control, SymbolicVariableKind::Array);
    let subscripts: Vec<String> = element.subscripts.iter().map(ToString::to_string).collect();
    assert_eq!(subscripts, ["1", "2"]);
}

/// A structure member is not a control variable any dialect accepts.
#[test]
fn parse_when_for_control_is_structure_member_then_syntax_error() {
    let source = "
PROGRAM main
FOR s.x := 0 TO 3 DO
    n := n + 1;
END_FOR;
END_PROGRAM";
    assert!(parse_program(source, &FileId::default(), &CompilerOptions::default()).is_err());
}
