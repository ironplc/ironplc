//! End-to-end tests of a TwinCAT global variable list (`.TcGVL`): a
//! program's initializers name the list's constants through the list's
//! name (`GVL.cLimit`), and the program runs with the values they name.
//!
//! Each object is read from TwinCAT XML the way a project's files are, so
//! the path is the whole one: read → analyze → compile → run on the VM.

use ironplc_analyzer::stages::analyze;
use ironplc_dsl::common::Library;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_sources::{parse_source, FileType};

use crate::common::Snapshot;

/// A `.TcGVL` object, the list `name` declared by `declaration`.
pub(crate) fn gvl(name: &str, declaration: &str) -> (String, String) {
    let content = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1" ProductVersion="3.1.4024.12">
  <GVL Name="{name}" Id="{{a1d4f6c2-8e39-4b07-95c1-2f6e8d3b7a40}}">
    <Declaration><![CDATA[{declaration}
]]></Declaration>
  </GVL>
</TcPlcObject>"#
    );
    (format!("{name}.TcGVL"), content)
}

/// A `.TcDUT` object, the type `name` declared by `declaration`.
fn dut(name: &str, declaration: &str) -> (String, String) {
    let content = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1" ProductVersion="3.1.4024.12">
  <DUT Name="{name}" Id="{{5b2e8a17-c3d4-4f90-8e61-7a9c0d2f4b35}}">
    <Declaration><![CDATA[{declaration}
]]></Declaration>
  </DUT>
</TcPlcObject>"#
    );
    (format!("{name}.TcDUT"), content)
}

/// A `.TcPOU` object, the program `MAIN` with `variables` and `body`.
pub(crate) fn main_program(variables: &str, body: &str) -> (String, String) {
    let content = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1" ProductVersion="3.1.4024.12">
  <POU Name="MAIN" Id="{{e8f03b5d-1a62-4c7e-b9d4-6c2a5f1e8d93}}" SpecialFunc="None">
    <Declaration><![CDATA[PROGRAM MAIN
VAR
{variables}
END_VAR
]]></Declaration>
    <Implementation>
      <ST><![CDATA[{body}]]></ST>
    </Implementation>
  </POU>
</TcPlcObject>"#
    );
    ("MAIN.TcPOU".to_owned(), content)
}

/// Reads each object as a TwinCAT file, analyzes them together, compiles,
/// and runs one scan.
pub(crate) fn run(objects: &[(String, String)]) -> Snapshot {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let libraries: Vec<Library> = objects
        .iter()
        .map(|(file, content)| {
            parse_source(
                FileType::TwinCat,
                content,
                &FileId::from_string(file),
                &options,
            )
            .unwrap()
        })
        .collect();
    let inputs: Vec<&Library> = libraries.iter().collect();
    let (analyzed, context) = analyze(&inputs, &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );

    Snapshot::run_analyzed(&analyzed, &context, &options)
}

/// The list of the issue (2589): a `qualified_only` list with one constant.
fn limit_list() -> (String, String) {
    gvl(
        "GVL",
        "{attribute 'qualified_only'}
VAR_GLOBAL CONSTANT
\tcLimit : INT := 5;
END_VAR",
    )
}

#[test]
fn end_to_end_when_initializer_names_list_constant_then_starts_at_its_value() {
    let snapshot = run(&[
        limit_list(),
        main_program("\tnLimit : INT := GVL.cLimit;", ""),
    ]);

    assert_eq!(5, snapshot.read_as::<i32>("nLimit"));
}

#[test]
fn end_to_end_when_alias_type_initialized_through_list_then_starts_at_its_value() {
    let snapshot = run(&[
        limit_list(),
        dut("T_Count", "TYPE T_Count : INT := 0;\nEND_TYPE"),
        main_program("\tnCount : T_Count := GVL.cLimit;", ""),
    ]);

    assert_eq!(5, snapshot.read_as::<i32>("nCount"));
}

#[test]
fn end_to_end_when_initializer_expression_uses_list_constant_then_starts_at_its_value() {
    let snapshot = run(&[
        limit_list(),
        main_program("\tnNext : INT := GVL.cLimit * 2 + 1;", ""),
    ]);

    assert_eq!(11, snapshot.read_as::<i32>("nNext"));
}

#[test]
fn end_to_end_when_type_default_names_list_constant_then_variable_starts_at_it() {
    let snapshot = run(&[
        limit_list(),
        dut("T_Limit", "TYPE T_Limit : INT := GVL.cLimit;\nEND_TYPE"),
        main_program("\tnDefault : T_Limit;", ""),
    ]);

    assert_eq!(5, snapshot.read_as::<i32>("nDefault"));
}

/// The value an initializer gives is the variable's value before the body
/// runs, so the scan starts from it.
#[test]
fn end_to_end_when_body_uses_variable_initialized_through_list_then_scan_starts_from_it() {
    let snapshot = run(&[
        limit_list(),
        main_program(
            "\tnLimit : INT := GVL.cLimit;\n\tnTotal : INT := GVL.cLimit;",
            "nTotal := nTotal + nLimit;",
        ),
    ]);

    assert_eq!(10, snapshot.read_as::<i32>("nTotal"));
}

/// Two lists may declare the same name: each list's name reaches its own.
#[test]
fn end_to_end_when_two_lists_declare_same_name_then_each_list_name_reaches_its_own() {
    let snapshot = run(&[
        gvl(
            "GVL_IO",
            "VAR_GLOBAL CONSTANT\n\tcLimit : INT := 5;\nEND_VAR",
        ),
        gvl(
            "GVL_HMI",
            "VAR_GLOBAL CONSTANT\n\tcLimit : INT := 7;\nEND_VAR",
        ),
        main_program(
            "\tnIo : INT := GVL_IO.cLimit;\n\tnHmi : INT := GVL_HMI.cLimit;",
            "",
        ),
    ]);

    assert_eq!(5, snapshot.read_as::<i32>("nIo"));
    assert_eq!(7, snapshot.read_as::<i32>("nHmi"));
}

/// A list may declare a pointer and a reference directly, as TcUnit's
/// `GVL_TcUnit` declares `CurrentTestSuiteBeingCalled : POINTER TO
/// FB_TestSuite`: the project analyzes, compiles and runs.
#[test]
fn end_to_end_when_list_declares_pointer_and_reference_then_program_runs() {
    let snapshot = run(&[
        gvl(
            "GVL",
            "{attribute 'qualified_only'}
VAR_GLOBAL
\tpCurrent : POINTER TO FB_Suite;
\trCount : REFERENCE TO INT;
END_VAR",
        ),
        fb_suite(),
        main_program("\tnCount : INT;", "nCount := nCount + 1;"),
    ]);

    assert_eq!(1, snapshot.read_as::<i32>("nCount"));
}

/// A `.TcPOU` object, the empty function block `FB_Suite`.
fn fb_suite() -> (String, String) {
    let content = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1" ProductVersion="3.1.4024.12">
  <POU Name="FB_Suite" Id="{c41f7e92-5b3a-4d18-a6e0-9d2b8f3c7a51}" SpecialFunc="None">
    <Declaration><![CDATA[FUNCTION_BLOCK FB_Suite
VAR
	nTests : INT;
END_VAR
]]></Declaration>
    <Implementation>
      <ST><![CDATA[nTests := nTests + 1;]]></ST>
    </Implementation>
  </POU>
</TcPlcObject>"#;
    ("FB_Suite.TcPOU".to_owned(), content.to_owned())
}
