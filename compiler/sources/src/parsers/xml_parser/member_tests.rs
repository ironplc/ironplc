//! Methods and properties CODESYS exports in a POU's `<addData>` become the
//! POU's `methods` and `properties`, whether the POU is a function block or
//! a program. The fixtures follow the shape of a CODESYS V3.5 export.

use super::*;
use ironplc_dsl::common::{
    FunctionBlockDeclaration, FunctionReturnType, LibraryElementKind, ProgramDeclaration,
    VariableType,
};
use ironplc_dsl::core::Id;
use ironplc_dsl::member_qualifier::AccessSpecifier;

fn test_file_id() -> FileId {
    FileId::from_string("test.xml")
}

/// A project holding one POU, `pou`, which is spliced in verbatim.
fn project_with_pou(pou: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<project xmlns="http://www.plcopen.org/xml/tc6_0201">
  <fileHeader companyName="Test" productName="Test" productVersion="1.0" creationDateTime="2024-01-01T00:00:00"/>
  <contentHeader name="TestProject">
    <coordinateInfo>
      <fbd><scaling x="1" y="1"/></fbd>
      <ld><scaling x="1" y="1"/></ld>
      <sfc><scaling x="1" y="1"/></sfc>
    </coordinateInfo>
  </contentHeader>
  <types>
    <dataTypes/>
    <pous>
{pou}
    </pous>
  </types>
</project>"#
    )
}

const METHOD_DATA: &str = r#"
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="Sum2" ObjectId="00000000-0000-0000-0000-000000000001">
              <interface>
                <returnType><INT /></returnType>
                <inputVars>
                  <variable name="a"><type><INT /></type></variable>
                  <variable name="b"><type><INT /></type></variable>
                </inputVars>
                <localVars>
                  <variable name="tmp"><type><INT /></type></variable>
                </localVars>
                <addData>
                  <data name="http://www.3s-software.com/plcopenxml/accessmodifiers" handleUnknown="implementation">
                    <AccessModifiers Private="true" />
                  </data>
                </addData>
              </interface>
              <body>
                <ST><xhtml xmlns="http://www.w3.org/1999/xhtml">tmp := a + b;
Sum2 := tmp;</xhtml></ST>
              </body>
              <addData />
            </Method>
            <Method name="Reset" ObjectId="00000000-0000-0000-0000-000000000002">
              <interface />
              <body>
                <ST><xhtml xmlns="http://www.w3.org/1999/xhtml">count := 0;</xhtml></ST>
              </body>
              <addData />
            </Method>
          </data>
          <data name="http://www.3s-software.com/plcopenxml/property" handleUnknown="implementation">
            <Property name="Count" ObjectId="00000000-0000-0000-0000-000000000003">
              <interface>
                <returnType><INT /></returnType>
              </interface>
              <SetAccessor>
                <interface />
                <body>
                  <ST><xhtml xmlns="http://www.w3.org/1999/xhtml">count := Count;</xhtml></ST>
                </body>
                <addData />
              </SetAccessor>
              <GetAccessor>
                <interface />
                <body>
                  <ST><xhtml xmlns="http://www.w3.org/1999/xhtml">Count := count;</xhtml></ST>
                </body>
                <addData />
              </GetAccessor>
              <addData />
            </Property>
          </data>
        </addData>"#;

fn pou(name: &str, pou_type: &str, add_data: &str) -> String {
    format!(
        r#"      <pou name="{name}" pouType="{pou_type}">
        <interface>
          <localVars>
            <variable name="count"><type><INT /></type></variable>
          </localVars>
        </interface>
        <body>
          <ST><xhtml xmlns="http://www.w3.org/1999/xhtml">count := count + 1;</xhtml></ST>
        </body>{add_data}
      </pou>"#
    )
}

fn only_element(xml: &str) -> LibraryElementKind {
    let library = parse(xml, &test_file_id(), &CompilerOptions::default()).unwrap();
    assert_eq!(library.elements.len(), 1);
    library.elements.into_iter().next().unwrap()
}

fn only_function_block(xml: &str) -> FunctionBlockDeclaration {
    match only_element(xml) {
        LibraryElementKind::FunctionBlockDeclaration(fb) => fb,
        other => panic!("expected FunctionBlockDeclaration, got {other:?}"),
    }
}

fn only_program(xml: &str) -> ProgramDeclaration {
    match only_element(xml) {
        LibraryElementKind::ProgramDeclaration(program) => program,
        other => panic!("expected ProgramDeclaration, got {other:?}"),
    }
}

#[test]
fn parse_when_function_block_has_methods_then_methods_in_document_order() {
    let fb = only_function_block(&project_with_pou(&pou(
        "FB_Counter",
        "functionBlock",
        METHOD_DATA,
    )));

    let names: Vec<&Id> = fb.methods.iter().map(|m| &m.name).collect();
    assert_eq!(names, [&Id::from("Sum2"), &Id::from("Reset")]);
}

#[test]
fn parse_when_method_has_interface_then_return_type_variables_and_body_kept() {
    let fb = only_function_block(&project_with_pou(&pou(
        "FB_Counter",
        "functionBlock",
        METHOD_DATA,
    )));
    let method = &fb.methods[0];

    assert!(matches!(
        &method.return_type,
        Some(FunctionReturnType::Named(name)) if name.to_string() == "INT"
    ));
    let variables: Vec<(String, VariableType)> = method
        .variables
        .iter()
        .map(|v| (v.identifier.to_string(), v.var_type.clone()))
        .collect();
    assert_eq!(
        variables,
        [
            ("a".to_string(), VariableType::Input),
            ("b".to_string(), VariableType::Input),
            ("tmp".to_string(), VariableType::Var),
        ]
    );
    assert_eq!(method.body.len(), 2);
    assert!(fb.methods[1].return_type.is_none());
}

#[test]
fn parse_when_method_has_access_modifier_then_qualifier_set() {
    let fb = only_function_block(&project_with_pou(&pou(
        "FB_Counter",
        "functionBlock",
        METHOD_DATA,
    )));

    assert_eq!(
        fb.methods[0].qualifiers.access(),
        Some(AccessSpecifier::Private)
    );
    assert!(fb.methods[1].qualifiers.is_empty());
}

#[test]
fn parse_when_property_has_both_accessors_then_get_and_set_kept() {
    let fb = only_function_block(&project_with_pou(&pou(
        "FB_Counter",
        "functionBlock",
        METHOD_DATA,
    )));

    assert_eq!(fb.properties.len(), 1);
    let property = &fb.properties[0];
    assert_eq!(property.name, Id::from("Count"));
    let get = property.get.as_ref().unwrap();
    assert!(get.return_type.is_some());
    assert_eq!(get.body.len(), 1);
    let set = property.set.as_ref().unwrap();
    // The implicit input that holds the value assigned.
    assert_eq!(set.implicit_variables.len(), 1);
    assert_eq!(set.body.len(), 1);
}

#[test]
fn parse_when_program_has_members_then_members_and_body_kept() {
    let program = only_program(&project_with_pou(&pou("main", "program", METHOD_DATA)));

    assert_eq!(program.methods.len(), 2);
    assert_eq!(program.properties.len(), 1);
    assert!(matches!(
        &program.body,
        ironplc_dsl::common::FunctionBlockBodyKind::Statements(statements)
            if statements.body.len() == 1
    ));
}

#[test]
fn parse_when_pou_has_no_member_data_then_no_members() {
    let other_data = r#"
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/objectid" handleUnknown="discard">
            <ObjectId>00000000-0000-0000-0000-000000000009</ObjectId>
          </data>
        </addData>"#;
    let fb = only_function_block(&project_with_pou(&pou(
        "FB_Counter",
        "functionBlock",
        other_data,
    )));

    assert!(fb.methods.is_empty());
    assert!(fb.properties.is_empty());
}

/// The method's body is parsed, not carried as text: a syntax error in it
/// fails the file.
#[test]
fn parse_when_method_body_has_syntax_error_then_p0002() {
    let xml = project_with_pou(&pou(
        "FB_Counter",
        "functionBlock",
        &METHOD_DATA.replace("count := 0;", "count := := 0;"),
    ));

    let diagnostic = parse(&xml, &test_file_id(), &CompilerOptions::default()).unwrap_err();

    assert_eq!(diagnostic.code, "P0002");
}

#[test]
fn parse_when_method_body_is_fbd_then_p9003() {
    let fbd_method = r#"
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="Draw">
              <interface />
              <body><FBD /></body>
            </Method>
          </data>
        </addData>"#;
    let xml = project_with_pou(&pou("FB_Counter", "functionBlock", fbd_method));

    let diagnostic = parse(&xml, &test_file_id(), &CompilerOptions::default()).unwrap_err();

    assert_eq!(diagnostic.code, Problem::XmlBodyTypeNotSupported.code());
    assert!(diagnostic.primary.message.contains("Method 'Draw'"));
}

#[test]
fn parse_when_property_has_no_return_type_then_p0007() {
    let untyped = r#"
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/property" handleUnknown="implementation">
            <Property name="Count">
              <interface />
            </Property>
          </data>
        </addData>"#;
    let xml = project_with_pou(&pou("FB_Counter", "functionBlock", untyped));

    let diagnostic = parse(&xml, &test_file_id(), &CompilerOptions::default()).unwrap_err();

    assert_eq!(diagnostic.code, Problem::XmlSchemaViolation.code());
}

/// A POU's `<addData>` with one method, `Area`, whose declaration CODESYS
/// copied into `<InterfaceAsPlainText>` as `plain_text`. The method's body is
/// empty, as CODESYS exports an ABSTRACT method's.
fn method_with_plain_text(plain_text: &str) -> String {
    format!(
        r#"
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="Area" ObjectId="00000000-0000-0000-0000-000000000004">
              <interface>
                <returnType><REAL /></returnType>
              </interface>
              <body>
                <ST><xhtml xmlns="http://www.w3.org/1999/xhtml" /></ST>
              </body>
              <InterfaceAsPlainText>
                <xhtml xmlns="http://www.w3.org/1999/xhtml">{plain_text}</xhtml>
              </InterfaceAsPlainText>
              <addData />
            </Method>
          </data>
        </addData>"#
    )
}

fn parse_method_with_plain_text(
    plain_text: &str,
) -> Result<ironplc_dsl::common::Library, ironplc_dsl::diagnostic::Diagnostic> {
    let xml = project_with_pou(&pou(
        "FB_Shape",
        "functionBlock",
        &method_with_plain_text(plain_text),
    ));
    parse(&xml, &test_file_id(), &CompilerOptions::default())
}

/// CODESYS writes ABSTRACT only in the declaration's text. The method is
/// reported rather than read as a concrete method that does nothing.
#[test]
fn parse_when_method_plain_text_says_abstract_then_p9999() {
    for plain_text in [
        "METHOD PUBLIC ABSTRACT Area : REAL\n",
        "method abstract Area : REAL\n",
        "{attribute 'hide'}\n// The area\nMETHOD ABSTRACT Area : REAL\nVAR_INPUT\nEND_VAR\n",
    ] {
        let diagnostic = parse_method_with_plain_text(plain_text).unwrap_err();

        assert_eq!(diagnostic.code, "P9999", "{plain_text}");
        assert!(
            diagnostic
                .primary
                .message
                .contains("ABSTRACT method 'Area'"),
            "{plain_text}"
        );
    }
}

#[test]
fn parse_when_method_plain_text_not_abstract_then_method_kept() {
    for plain_text in [
        "METHOD PUBLIC FINAL Area : REAL\n",
        "METHOD Area : REAL // ABSTRACT in FB_Base\n",
        "(* METHOD ABSTRACT Area : REAL *)\nMETHOD Area : REAL\n",
        "METHOD Area : REAL\nVAR\n    abstract_count : INT;\nEND_VAR\n",
    ] {
        let library = parse_method_with_plain_text(plain_text).unwrap();

        match &library.elements[0] {
            LibraryElementKind::FunctionBlockDeclaration(fb) => {
                assert_eq!(fb.methods.len(), 1, "{plain_text}");
            }
            other => panic!("expected FunctionBlockDeclaration, got {other:?}"),
        }
    }
}

#[test]
fn parse_when_property_plain_text_says_abstract_then_p9999() {
    let abstract_property = r#"
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/property" handleUnknown="implementation">
            <Property name="Count" ObjectId="00000000-0000-0000-0000-000000000005">
              <interface>
                <returnType><INT /></returnType>
              </interface>
              <GetAccessor>
                <interface />
                <body>
                  <ST><xhtml xmlns="http://www.w3.org/1999/xhtml" /></ST>
                </body>
                <addData />
              </GetAccessor>
              <InterfaceAsPlainText>
                <xhtml xmlns="http://www.w3.org/1999/xhtml">PROPERTY PUBLIC ABSTRACT Count : INT</xhtml>
              </InterfaceAsPlainText>
              <addData />
            </Property>
          </data>
        </addData>"#;
    let xml = project_with_pou(&pou("FB_Counter", "functionBlock", abstract_property));

    let diagnostic = parse(&xml, &test_file_id(), &CompilerOptions::default()).unwrap_err();

    assert_eq!(diagnostic.code, "P9999");
    assert!(diagnostic
        .primary
        .message
        .contains("ABSTRACT property 'Count'"));
}
