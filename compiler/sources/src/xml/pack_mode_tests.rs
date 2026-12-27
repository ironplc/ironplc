//! Tests that a structure read from PLCopen XML has the `pack_mode` that
//! CODESYS stores in the type's `<addData>`.

use ironplc_dsl::common::{DataTypeDeclarationKind, LibraryElementKind};
use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::parsers::xml_parser;

/// A structure whose `<dataType>` holds `add_data`.
fn structure_with(add_data: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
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
    <dataTypes>
      <dataType name="Point">
        <baseType>
          <struct>
            <variable name="X"><type><INT/></type></variable>
          </struct>
        </baseType>
        {add_data}
      </dataType>
    </dataTypes>
    <pous/>
  </types>
</project>"#
    )
}

#[rstest]
#[case::without_attributes("", None)]
#[case::pack_mode(
    r#"<addData><data name="attributes"><Attributes><Attribute Name="pack_mode" Value="1"/></Attributes></data></addData>"#,
    Some("1")
)]
#[case::pack_mode_without_value(
    r#"<addData><data name="attributes"><Attributes><Attribute Name="pack_mode"/></Attributes></data></addData>"#,
    Some("")
)]
#[case::other_attribute(
    r#"<addData><data name="attributes"><Attributes><Attribute Name="strict" Value=""/></Attributes></data></addData>"#,
    None
)]
fn parse_when_structure_then_has_pack_mode_of_add_data(
    #[case] add_data: &str,
    #[case] expected: Option<&str>,
) {
    let xml = structure_with(add_data);

    let library = xml_parser::parse(&xml, &FileId::default(), &CompilerOptions::default()).unwrap();

    let pack_modes: Vec<_> = library
        .elements
        .iter()
        .filter_map(|element| match element {
            LibraryElementKind::DataTypeDeclaration(DataTypeDeclarationKind::Structure(
                structure,
            )) => Some(structure.pack_mode.as_deref()),
            _ => None,
        })
        .collect();
    assert_eq!(pack_modes, [expected]);
}
