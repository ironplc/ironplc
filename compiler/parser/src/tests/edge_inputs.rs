//! Inputs declared `R_EDGE` or `F_EDGE`: each is a `VAR_INPUT` like any
//! other, in its place among the block's inputs, marked with its edge.

use super::common::*;
use dsl::common::EdgeDirection;

/// The name, section and edge of each variable of the first element of
/// `library`, a function block.
fn inputs(library: &Library) -> Vec<(String, VariableType, Option<EdgeDirection>)> {
    let block = cast!(
        &library.elements[0],
        LibraryElementKind::FunctionBlockDeclaration
    );
    block
        .variables
        .iter()
        .map(|decl| {
            (
                decl.identifier.to_string(),
                decl.var_type.clone(),
                decl.edge,
            )
        })
        .collect()
}

#[test]
fn parse_when_edge_inputs_among_inputs_then_inputs_in_declaration_order() {
    let library = parse_text(
        "FUNCTION_BLOCK F
VAR_INPUT
    r, s : BOOL R_EDGE;
    v : INT;
    f : BOOL F_EDGE;
END_VAR
END_FUNCTION_BLOCK",
    );

    assert_eq!(
        inputs(&library),
        [
            ("r".into(), VariableType::Input, Some(EdgeDirection::Rising)),
            ("s".into(), VariableType::Input, Some(EdgeDirection::Rising)),
            ("v".into(), VariableType::Input, None),
            (
                "f".into(),
                VariableType::Input,
                Some(EdgeDirection::Falling)
            ),
        ]
    );
}

#[test]
fn parse_when_edge_input_in_program_then_input_with_edge() {
    let library = parse_text(
        "PROGRAM main
VAR_INPUT x : BOOL R_EDGE; END_VAR
END_PROGRAM",
    );

    let program = cast!(&library.elements[0], LibraryElementKind::ProgramDeclaration);
    assert_eq!(program.variables.len(), 1);
    assert_eq!(program.variables[0].var_type, VariableType::Input);
    assert_eq!(program.variables[0].edge, Some(EdgeDirection::Rising));
}

/// The standard's grammar takes only `BOOL` before the qualifier; any other
/// type name parses, so that the analyzer reports it (P4110) rather than the
/// parser a syntax error at the qualifier.
#[test]
fn parse_when_edge_input_not_bool_then_input_with_edge() {
    let library = parse_text(
        "FUNCTION_BLOCK F
VAR_INPUT
    i : INT R_EDGE;
    t : TON F_EDGE;
END_VAR
END_FUNCTION_BLOCK",
    );

    assert_eq!(
        inputs(&library),
        [
            ("i".into(), VariableType::Input, Some(EdgeDirection::Rising)),
            (
                "t".into(),
                VariableType::Input,
                Some(EdgeDirection::Falling)
            ),
        ]
    );
}
