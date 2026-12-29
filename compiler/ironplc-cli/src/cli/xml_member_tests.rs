//! A method or property in a PLCopen XML file is checked against the
//! dialect the way one written in Structured Text is: the reader keeps it,
//! and the analyzer reports it when the options do not allow it.

use ironplc_parser::options::{CompilerOptions, Dialect};

/// A CODESYS-style export holding one POU of `pou_type` with one method.
fn project_xml(pou_type: &str) -> String {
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
      <pou name="Counter" pouType="{pou_type}">
        <interface>
          <localVars>
            <variable name="count"><type><INT /></type></variable>
          </localVars>
        </interface>
        <body>
          <ST><xhtml xmlns="http://www.w3.org/1999/xhtml">count := count + 1;</xhtml></ST>
        </body>
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="Reset">
              <interface />
              <body>
                <ST><xhtml xmlns="http://www.w3.org/1999/xhtml">count := 0;</xhtml></ST>
              </body>
            </Method>
          </data>
        </addData>
      </pou>
    </pous>
  </types>
</project>"#
    )
}

/// The problem codes checking the file `xml` under `options` reports.
fn check_codes(xml: &str, options: CompilerOptions) -> Vec<String> {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("plc.xml");
    std::fs::write(&path, xml).unwrap();
    let (mut project, _) = super::create_project(&[path], options, &[], &[]);
    ironplc_project::project::Project::semantic(&mut project)
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

#[test]
fn check_when_xml_function_block_method_and_default_dialect_then_p4107() {
    let codes = check_codes(&project_xml("functionBlock"), CompilerOptions::default());

    assert_eq!(codes, ["P4107"]);
}

#[test]
fn check_when_xml_function_block_method_and_codesys_dialect_then_ok() {
    let codes = check_codes(
        &project_xml("functionBlock"),
        CompilerOptions::from_dialect(Dialect::Codesys),
    );

    assert!(codes.is_empty(), "{codes:?}");
}

#[test]
fn check_when_xml_program_method_and_ed3_dialect_then_p4108() {
    let codes = check_codes(
        &project_xml("program"),
        CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
    );

    assert_eq!(codes, ["P4108"]);
}

#[test]
fn check_when_xml_program_method_and_codesys_dialect_then_ok() {
    let codes = check_codes(
        &project_xml("program"),
        CompilerOptions::from_dialect(Dialect::Codesys),
    );

    assert!(codes.is_empty(), "{codes:?}");
}
