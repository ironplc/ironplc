//! A `.TcPOU` stores a program's `<Method>` and `<Property>` elements the way
//! it stores a function block's: as siblings after its `<Implementation>`.
//! The reader puts them before the program's body, where
//! `program_declaration` takes them.

use super::tests::{opts_with_fb_inheritance, test_file_id};
use super::*;
use ironplc_dsl::common::{FunctionBlockBodyKind, LibraryElementKind, ProgramDeclaration};
use ironplc_dsl::core::Id;

const PROGRAM_WITH_MEMBERS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <POU Name="MAIN" Id="{00000000-0000-0000-0000-000000000000}" SpecialFunc="None">
    <Declaration><![CDATA[PROGRAM MAIN
VAR
    speed : REAL;
END_VAR]]></Declaration>
    <Implementation>
      <ST><![CDATA[speed := 0.0;]]></ST>
    </Implementation>
    <Method Name="SetSpeed" Id="{00000000-0000-0000-0000-000000000001}">
      <Declaration><![CDATA[METHOD SetSpeed
VAR_INPUT
    value : REAL;
END_VAR]]></Declaration>
      <Implementation>
        <ST><![CDATA[speed := value;]]></ST>
      </Implementation>
    </Method>
    <Property Name="Speed" Id="{00000000-0000-0000-0000-000000000002}">
      <Declaration><![CDATA[PROPERTY Speed : REAL]]></Declaration>
      <Get Name="Get" Id="{00000000-0000-0000-0000-000000000003}">
        <Declaration><![CDATA[]]></Declaration>
        <Implementation>
          <ST><![CDATA[Speed := speed;]]></ST>
        </Implementation>
      </Get>
    </Property>
  </POU>
</TcPlcObject>"#;

fn only_program(library: Library) -> ProgramDeclaration {
    assert_eq!(library.elements.len(), 1);
    match library.elements.into_iter().next() {
        Some(LibraryElementKind::ProgramDeclaration(decl)) => decl,
        other => panic!("expected ProgramDeclaration, got {other:?}"),
    }
}

#[test]
fn parse_when_program_pou_with_members_then_members_and_body_kept() {
    let library = parse(
        PROGRAM_WITH_MEMBERS,
        &test_file_id(),
        &opts_with_fb_inheritance(),
    )
    .unwrap();
    let program = only_program(library);

    assert_eq!(program.methods.len(), 1);
    assert_eq!(program.methods[0].name, Id::from("SetSpeed"));
    assert_eq!(program.methods[0].variables.len(), 1);
    assert_eq!(program.properties.len(), 1);
    assert_eq!(program.properties[0].name, Id::from("Speed"));
    assert!(matches!(
        &program.body,
        FunctionBlockBodyKind::Statements(statements) if statements.body.len() == 1
    ));
}

#[test]
fn parse_when_program_method_has_syntax_error_then_position_points_into_method() {
    let xml = PROGRAM_WITH_MEMBERS.replace("speed := value;", "INVALID SYNTAX HERE !!!");

    let diagnostic = parse(&xml, &test_file_id(), &opts_with_fb_inheritance()).unwrap_err();

    let method_start = xml.find("<Method ").unwrap();
    let property_start = xml.find("<Property ").unwrap();
    assert!(
        (method_start..property_start).contains(&diagnostic.primary.location.start),
        "error at {} should be inside the <Method> ({method_start}..{property_start})",
        diagnostic.primary.location.start
    );
}
