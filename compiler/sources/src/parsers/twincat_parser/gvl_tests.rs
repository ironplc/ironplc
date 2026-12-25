//! Tests for reading a `<GVL>` element (a `.TcGVL` file) as a named global
//! variable list.

use super::*;
use ironplc_dsl::common::{DeclarationQualifier, GlobalVariableList, LibraryElementKind};
use ironplc_dsl::core::{Id, Located};
use ironplc_parser::options::Dialect;

fn file_id() -> FileId {
    FileId::from_string("test.TcGVL")
}

/// TwinCAT accepts a `VAR_GLOBAL` outside a `CONFIGURATION`, and pragmas.
fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// A `<GVL>` element named `name` whose declaration is `declaration`.
fn gvl(name: &str, declaration: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <GVL Name="{name}" Id="{{00000000-0000-0000-0000-000000000000}}">
    <Declaration><![CDATA[{declaration}]]></Declaration>
  </GVL>
</TcPlcObject>"#
    )
}

/// The only element of `library`, which has to be a global variable list.
fn only_list(library: &Library) -> &GlobalVariableList {
    assert_eq!(1, library.elements.len());
    match &library.elements[0] {
        LibraryElementKind::GlobalVariableList(list) => list,
        other => panic!("expected a global variable list, found {other:?}"),
    }
}

#[test]
fn parse_when_gvl_then_list_named_by_name_attribute() {
    let xml = gvl(
        "GVL",
        "{attribute 'qualified_only'}
VAR_GLOBAL CONSTANT
    cLimit : INT := 5;
END_VAR",
    );

    let library = parse(&xml, &file_id(), &twincat()).unwrap();

    let list = only_list(&library);
    assert_eq!(Id::from("GVL"), list.name);
    assert_eq!(1, list.variables.len());
    assert_eq!("cLimit", list.variables[0].identifier.to_string());
}

#[test]
fn parse_when_gvl_then_name_span_is_name_attribute_value() {
    let xml = gvl("GVL_Main", "VAR_GLOBAL\n    x : INT;\nEND_VAR");

    let library = parse(&xml, &file_id(), &twincat()).unwrap();

    let span = only_list(&library).name.span();
    assert_eq!("GVL_Main", &xml[span.start..span.end]);
    assert_eq!(file_id(), span.file_id);
}

#[test]
fn parse_when_gvl_then_variable_positions_point_into_xml() {
    let xml = gvl("GVL", "VAR_GLOBAL\n    gCounter : INT;\nEND_VAR");

    let library = parse(&xml, &file_id(), &twincat()).unwrap();

    let span = only_list(&library).variables[0].identifier.span();
    assert_eq!("gCounter", &xml[span.start..span.end]);
}

#[test]
fn parse_when_gvl_has_several_blocks_then_one_list_holds_all_in_order() {
    let xml = gvl(
        "GVL",
        "VAR_GLOBAL CONSTANT
    cLimit : INT := 5;
END_VAR
VAR_GLOBAL
    nCount : INT;
    bRun : BOOL;
END_VAR",
    );

    let library = parse(&xml, &file_id(), &twincat()).unwrap();

    let list = only_list(&library);
    let names: Vec<String> = list
        .variables
        .iter()
        .map(|var| var.identifier.to_string())
        .collect();
    assert_eq!(vec!["cLimit", "nCount", "bRun"], names);
    assert_eq!(DeclarationQualifier::Constant, list.variables[0].qualifier);
    assert_eq!(
        DeclarationQualifier::Unspecified,
        list.variables[1].qualifier
    );
}

#[test]
fn parse_when_gvl_has_no_name_attribute_then_p0009() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <GVL Id="{00000000-0000-0000-0000-000000000000}">
    <Declaration><![CDATA[VAR_GLOBAL
    x : INT;
END_VAR]]></Declaration>
  </GVL>
</TcPlcObject>"#;

    let diagnostic = parse(xml, &file_id(), &twincat()).unwrap_err();

    assert_eq!(Problem::TwinCatMalformed.code(), diagnostic.code);
    assert!(diagnostic.primary.message.contains("'Name'"));
}

#[test]
fn parse_when_gvl_declares_other_than_var_global_then_p0009() {
    let xml = gvl(
        "GVL",
        "VAR_GLOBAL
    x : INT;
END_VAR
TYPE Count : INT; END_TYPE",
    );

    let diagnostic = parse(&xml, &file_id(), &twincat()).unwrap_err();

    assert_eq!(Problem::TwinCatMalformed.code(), diagnostic.code);
    assert!(diagnostic.primary.message.contains("VAR_GLOBAL"));
}

#[test]
fn parse_when_gvl_has_syntax_error_then_position_points_into_xml() {
    let xml = gvl("GVL", "VAR_GLOBAL\n    x : INT :=;\nEND_VAR");

    let diagnostic = parse(&xml, &file_id(), &twincat()).unwrap_err();

    assert_eq!(Problem::SyntaxError.code(), diagnostic.code);
    let cdata_start = xml.find("VAR_GLOBAL").unwrap();
    assert!(diagnostic.primary.location.start > cdata_start);
}

#[test]
fn parse_when_gvl_has_qualified_only_attribute_then_list_is_qualified_only() {
    let block = "VAR_GLOBAL\n    x : INT;\nEND_VAR";
    let with_attribute = gvl("GVL", &format!("{{attribute 'qualified_only'}}\n{block}"));
    let without_attribute = gvl("GVL", block);

    let with_attribute = parse(&with_attribute, &file_id(), &twincat()).unwrap();
    let without_attribute = parse(&without_attribute, &file_id(), &twincat()).unwrap();

    assert!(only_list(&with_attribute).qualified_only);
    assert!(!only_list(&without_attribute).qualified_only);
}
