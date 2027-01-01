//! End-to-end tests of a TwinCAT global variable list (`.TcGVL`): a
//! program's initializers name the list's constants through the list's
//! name (`GVL.cLimit`) or by their own name (`cLimit`), and the program runs
//! with the values they name.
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
fn gvl(name: &str, declaration: &str) -> (String, String) {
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
fn main_program(variables: &str, body: &str) -> (String, String) {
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
fn run(objects: &[(String, String)]) -> Snapshot {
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

/// An array's bound may name the GVL's constant (issue 2712): the array
/// has the element the constant's value indexes.
#[test]
fn end_to_end_when_array_bound_names_gvl_constant_then_has_that_element() {
    let snapshot = run(&[
        limit_list(),
        main_program(
            "\tarr : ARRAY[0..GVL.cLimit] OF INT;\n\tnLast : INT;",
            "arr[5] := 3;\nnLast := arr[5];",
        ),
    ]);

    assert_eq!(3, snapshot.read_as::<i32>("nLast"));
}

/// A subrange type's bound may name the GVL's constant too, as TcUnit's
/// `GVL_TcUnit` bounds a subrange with `GVL_Param_TcUnit` constants.
#[test]
fn end_to_end_when_subrange_type_bound_names_gvl_constant_then_holds_its_bound() {
    let snapshot = run(&[
        limit_list(),
        dut("T_Index", "TYPE T_Index : UINT(1..GVL.cLimit);\nEND_TYPE"),
        main_program("\tnLast : T_Index;", "nLast := 5;"),
    ]);

    assert_eq!(5, snapshot.read_as::<i32>("nLast"));
}

/// TcUnit's `GVL_TcUnit` (line 43) declares an array sized by one GVL
/// constant whose element is a subrange bounded by another:
/// `ARRAY[1..GVL_Param_TcUnit.MaxNumberOfTestSuites] OF
/// UINT(1..GVL_Param_TcUnit.MaxNumberOfTestsForEachTestSuite)`.
#[test]
fn end_to_end_when_array_and_element_subrange_name_gvl_constants_then_runs() {
    let snapshot = run(&[
        limit_list(),
        main_program(
            "\tarr : ARRAY[1..GVL.cLimit] OF UINT(1..GVL.cLimit);\n\tnLast : UINT;",
            "arr[5] := 5;\nnLast := arr[5];",
        ),
    ]);

    assert_eq!(5, snapshot.read_as::<i32>("nLast"));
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

/// A `REFERENCE TO` of a list reads and writes the variable it is bound to,
/// named through the list's name or alone.
#[test]
fn end_to_end_when_list_declares_reference_then_bare_use_goes_through_it() {
    let snapshot = run(&[
        gvl(
            "GVL",
            "VAR_GLOBAL
\trCount : REFERENCE TO INT;
END_VAR",
        ),
        main_program(
            "\tnTarget : INT := 5;\n\tnThrough : INT;\n\tnAlone : INT;",
            "GVL.rCount REF= nTarget;
nThrough := GVL.rCount + 1;
GVL.rCount := 20;
nAlone := rCount + 1;
rCount := 30;",
        ),
    ]);

    assert_eq!(6, snapshot.read_as::<i32>("nThrough"));
    assert_eq!(21, snapshot.read_as::<i32>("nAlone"));
    assert_eq!(30, snapshot.read_as::<i32>("nTarget"));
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

/// A `.TcPOU` object, the POU `name` with `declaration` and `body`.
fn pou(name: &str, declaration: &str, body: &str) -> (String, String) {
    let content = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1" ProductVersion="3.1.4024.12">
  <POU Name="{name}" Id="{{7d3e9a14-2c6b-4f85-b0a7-3e1f9c4d6b28}}" SpecialFunc="None">
    <Declaration><![CDATA[{declaration}
]]></Declaration>
    <Implementation>
      <ST><![CDATA[{body}]]></ST>
    </Implementation>
  </POU>
</TcPlcObject>"#
    );
    (format!("{name}.TcPOU"), content)
}

/// The list `GVL_A` of issue 2710: a variable and a constant, reached
/// only through the list's name.
fn counter_list() -> (String, String) {
    gvl(
        "GVL_A",
        "{attribute 'qualified_only'}
VAR_GLOBAL
\tCounter : INT := 5;
END_VAR
VAR_GLOBAL CONSTANT
\tLimit : INT := 10;
END_VAR",
    )
}

/// REQ-LOW-lowering-231: a statement reads and writes a list's variable
/// through the list's name, and the variable starts at its initial value.
#[test]
fn end_to_end_when_statement_names_list_variable_then_reads_and_writes_it() {
    let snapshot = run(&[
        counter_list(),
        main_program(
            "\tr : INT;",
            "GVL_A.Counter := GVL_A.Counter + 1;\nr := GVL_A.Counter + GVL_A.Limit;",
        ),
    ]);

    assert_eq!(6, snapshot.read_as::<i32>("GVL_A.Counter"));
    assert_eq!(16, snapshot.read_as::<i32>("r"));
}

/// Two lists may declare one name, and each is its own variable.
#[test]
fn end_to_end_when_two_lists_declare_one_name_then_each_is_its_own_variable() {
    let snapshot = run(&[
        gvl("GVL_IO", "VAR_GLOBAL\n\tnValue : INT := 1;\nEND_VAR"),
        gvl("GVL_HMI", "VAR_GLOBAL\n\tnValue : INT := 2;\nEND_VAR"),
        main_program(
            "\tr : INT;",
            "GVL_IO.nValue := GVL_IO.nValue + 10;\nr := GVL_IO.nValue * 100 + GVL_HMI.nValue;",
        ),
    ]);

    assert_eq!(1102, snapshot.read_as::<i32>("r"));
}

/// A function reaches the same variable through the list's name as the
/// program does.
#[test]
fn end_to_end_when_function_names_list_variable_then_same_variable_as_program() {
    let snapshot = run(&[
        counter_list(),
        pou(
            "F_Next",
            "FUNCTION F_Next : INT",
            "GVL_A.Counter := GVL_A.Counter + 1;\nF_Next := GVL_A.Counter;",
        ),
        main_program("\tr : INT;", "r := F_Next();\nr := r + GVL_A.Counter;"),
    ]);

    assert_eq!(12, snapshot.read_as::<i32>("r"));
}

/// A list's function block instance is called through the list's name, and
/// keeps its state from one call to the next.
#[test]
fn end_to_end_when_call_goes_through_list_instance_then_runs_on_it() {
    let snapshot = run(&[
        gvl(
            "GVL_A",
            "{attribute 'qualified_only'}
VAR_GLOBAL
\tAcc : FB_Acc;
\tSuite : FB_Acc;
END_VAR",
        ),
        pou(
            "FB_Acc",
            "FUNCTION_BLOCK FB_Acc
VAR_INPUT
\tStep : INT;
END_VAR
VAR_OUTPUT
\tTotal : INT;
END_VAR",
            "Total := Total + Step;",
        ),
        main_program(
            "\ta : INT;\n\tc : INT;",
            "GVL_A.Acc(Step := 2);\na := GVL_A.Acc.Total;\nGVL_A.Suite(Step := 3);\nGVL_A.Suite(Step := 4);\nc := GVL_A.Suite.Total;",
        ),
    ]);

    assert_eq!(2, snapshot.read_as::<i32>("a"));
    assert_eq!(7, snapshot.read_as::<i32>("c"));
}

/// The list of issue 2718: constants and a variable, reached by name alone.
fn plain_list() -> (String, String) {
    gvl(
        "Constants",
        "VAR_GLOBAL CONSTANT
\tSTRING_LENGTH : INT := 5;
\tLIST_LENGTH : INT := 3;
END_VAR
VAR_GLOBAL
\tnCount : INT := 10;
END_VAR",
    )
}

/// REQ-VB-analyzer-075: every POU reads and writes the one variable, by its
/// bare name or through the list's.
#[test]
fn end_to_end_when_statements_name_list_variable_alone_then_read_and_write_it() {
    let snapshot = run(&[
        plain_list(),
        pou(
            "FB_W",
            "FUNCTION_BLOCK FB_W",
            "nCount := nCount + LIST_LENGTH;",
        ),
        main_program(
            "\tfbW : FB_W;\n\tr : INT;",
            "NCOUNT := nCount * 2;\nfbW();\nr := Constants.nCount;",
        ),
    ]);

    assert_eq!(23, snapshot.read_as::<i32>("Constants.nCount"));
    assert_eq!(23, snapshot.read_as::<i32>("r"));
}

/// REQ-VB-analyzer-076: a string length, a return type, an array bound and
/// an initializer take the constant's value.
#[test]
fn end_to_end_when_declarations_name_list_constant_alone_then_have_its_value() {
    let snapshot = run(&[
        plain_list(),
        pou(
            "F_Ret",
            "FUNCTION F_Ret : STRING(STRING_LENGTH)
VAR
\ts : STRING[STRING_LENGTH];
END_VAR",
            "s := 'abcdefgh';\nF_Ret := s;",
        ),
        main_program(
            "\tn : INT := LIST_LENGTH;\n\ta : ARRAY[1..LIST_LENGTH] OF INT;\n\tnLen : INT;",
            "a[3] := n + 1;\nn := a[3];\nnLen := LEN(F_Ret());",
        ),
    ]);

    assert_eq!(4, snapshot.read_as::<i32>("n"));
    assert_eq!(5, snapshot.read_as::<i32>("nLen"));
}

/// REQ-VB-analyzer-075: a list's instance is called by its name alone, and
/// is the one the list's name reaches.
#[test]
fn end_to_end_when_call_names_list_instance_alone_then_runs_on_it() {
    let snapshot = run(&[
        gvl("GVL_A", "VAR_GLOBAL\n\tAcc : FB_Acc;\nEND_VAR"),
        pou(
            "FB_Acc",
            "FUNCTION_BLOCK FB_Acc
VAR_INPUT
\tStep : INT;
END_VAR
VAR_OUTPUT
\tTotal : INT;
END_VAR",
            "Total := Total + Step;",
        ),
        main_program(
            "\tr : INT;",
            "Acc(Step := 2);\nGVL_A.Acc(Step := 3);\nr := Acc.Total;",
        ),
    ]);

    assert_eq!(5, snapshot.read_as::<i32>("r"));
}

/// REQ-VB-analyzer-077: the local variable is the one the body changes.
#[test]
fn end_to_end_when_local_variable_hides_list_variable_then_list_variable_unchanged() {
    let snapshot = run(&[
        plain_list(),
        main_program("\tnCount : INT := 1;", "nCount := nCount + 1;"),
    ]);

    assert_eq!(2, snapshot.read_as::<i32>("nCount"));
    assert_eq!(10, snapshot.read_as::<i32>("Constants.nCount"));
}
