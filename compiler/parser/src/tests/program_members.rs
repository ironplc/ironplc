//! Methods and properties in a PROGRAM go where they go in a function block:
//! between the variable blocks and the body. The grammar takes them whatever
//! the options; `--allow-program-methods` is enforced by the analyzer.

use super::common::*;

fn extract_program(library: &Library) -> &ProgramDeclaration {
    let element = library
        .elements
        .iter()
        .find(|e| matches!(e, LibraryElementKind::ProgramDeclaration(_)))
        .unwrap();
    cast!(element, LibraryElementKind::ProgramDeclaration)
}

#[test]
fn parse_when_program_members_precede_body_then_members_and_body_kept() {
    let source = "
PROGRAM main
VAR
    nValue : INT;
END_VAR
METHOD Reset
    nValue := 0;
END_METHOD
PROPERTY Value : INT
GET
    Value := nValue;
END_GET
END_PROPERTY
METHOD Add : INT
VAR_INPUT
    a : INT;
END_VAR
    Add := nValue + a;
END_METHOD
    nValue := nValue + 1;
END_PROGRAM";
    let library = parse_program(source, &FileId::default(), &opts_with_fb_inheritance()).unwrap();
    let program = extract_program(&library);

    let methods: Vec<&Id> = program.methods.iter().map(|m| &m.name).collect();
    assert_eq!(methods, [&Id::from("Reset"), &Id::from("Add")]);
    assert_eq!(program.properties.len(), 1);
    assert_eq!(program.variables.len(), 1);
    let body = cast!(&program.body, FunctionBlockBodyKind::Statements);
    assert_eq!(body.body.len(), 1);
}

#[test]
fn parse_when_program_method_follows_body_then_p0002_at_method() {
    let source = "
PROGRAM main
VAR
    nValue : INT;
END_VAR
    nValue := nValue + 1;
METHOD Reset
    nValue := 0;
END_METHOD
END_PROGRAM";
    let error = parse_program(source, &FileId::default(), &opts_with_fb_inheritance())
        .expect_err("a member after the body must be rejected");

    assert_eq!(error.code, "P0002");
    assert_eq!(error.primary.location.start, source.find("METHOD").unwrap());
}
