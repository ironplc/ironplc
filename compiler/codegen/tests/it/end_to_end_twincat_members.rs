//! End-to-end tests of METHOD and PROPERTY members read from TwinCAT
//! `.TcPOU` files.
//!
//! The reader rebuilds each POU's text from its `<Declaration>`, its
//! `<Implementation>` and its sibling `<Method>` and `<Property>` elements.
//! These tests compile and run the result under the TwinCAT dialect, one
//! library per file, as a project of several files is analyzed.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_sources::parsers::twincat_parser;

use crate::common::Snapshot;

/// Reads each `.TcPOU` text under the TwinCAT dialect, analyzes them
/// together, then compiles and runs them for one scan.
fn run(files: &[&str]) -> Snapshot {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let libraries: Vec<_> = files
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let file_id = FileId::from_string(&format!("POU{i}.TcPOU"));
            twincat_parser::parse(text, &file_id, &options).unwrap()
        })
        .collect();
    let libraries: Vec<_> = libraries.iter().collect();
    let (library, context) = ironplc_analyzer::stages::analyze(&libraries, &options).unwrap();
    Snapshot::run_analyzed(&library, &context, &options)
}

/// A function block whose `Accelerate` method has an input, a local and a
/// result, and whose `SetSpeed` method has an input only. The block also
/// has a `Limit` property, whose accessors are not compiled yet (nothing can
/// call a property): the methods must work alongside it.
const FB_MOTOR: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1" ProductVersion="3.1.4024.0">
  <POU Name="FB_Motor" Id="{2f61c8a4-70d3-4b19-8e52-c0a7d9316bf5}" SpecialFunc="None">
    <Declaration><![CDATA[FUNCTION_BLOCK FB_Motor
VAR_OUTPUT
    speed : REAL;
END_VAR
VAR
    _limit : REAL;
END_VAR
]]></Declaration>
    <Implementation>
      <ST><![CDATA[]]></ST>
    </Implementation>
    <Method Name="Accelerate" Id="{4b7e2d19-8c35-4f0a-a6e1-93d58c2b7f04}">
      <Declaration><![CDATA[METHOD Accelerate : REAL
VAR_INPUT
    delta : REAL;
END_VAR
VAR
    previous : REAL;
END_VAR
]]></Declaration>
      <Implementation>
        <ST><![CDATA[previous := speed;
speed := previous + delta;
Accelerate := speed;]]></ST>
      </Implementation>
    </Method>
    <Method Name="SetSpeed" Id="{8c05e37b-4d92-41a6-b7f0-1e63a852d4c7}">
      <Declaration><![CDATA[METHOD SetSpeed
VAR_INPUT
    value : REAL;
END_VAR
]]></Declaration>
      <Implementation>
        <ST><![CDATA[speed := value;]]></ST>
      </Implementation>
    </Method>
    <Property Name="Limit" Id="{6e1c3a58-0b2d-4e97-8f46-d2a9b7c1e035}">
      <Declaration><![CDATA[PROPERTY Limit : REAL
]]></Declaration>
      <Get Name="Get" Id="{a3d8f126-5c4b-4e0a-9b17-e6f02c8d4a59}">
        <Declaration><![CDATA[VAR
END_VAR
]]></Declaration>
        <Implementation>
          <ST><![CDATA[Limit := _limit;]]></ST>
        </Implementation>
      </Get>
      <Set Name="Set" Id="{c9e4b071-2f8d-4a36-b5c2-7d1e0f9a3b68}">
        <Declaration><![CDATA[VAR
END_VAR
]]></Declaration>
        <Implementation>
          <ST><![CDATA[_limit := Limit;]]></ST>
        </Implementation>
      </Set>
    </Property>
  </POU>
</TcPlcObject>"#;

/// A `MAIN` program with `declaration` as its variable blocks and `body` as
/// its statements.
fn main_pou(declaration: &str, body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1" ProductVersion="3.1.4024.0">
  <POU Name="MAIN" Id="{{9a3f04d7-2e6b-4c81-b5a0-73f18d92c6e4}}" SpecialFunc="None">
    <Declaration><![CDATA[PROGRAM MAIN
{declaration}
]]></Declaration>
    <Implementation>
      <ST><![CDATA[{body}]]></ST>
    </Implementation>
  </POU>
</TcPlcObject>"#
    )
}

#[test]
fn end_to_end_when_tcpou_method_has_input_local_and_result_then_runs() {
    let main = main_pou(
        "VAR\n    motor : FB_Motor;\n    first : REAL;\n    second : REAL;\nEND_VAR",
        "motor.SetSpeed(value := 1.0);\nfirst := motor.Accelerate(0.5);\nsecond := motor.Accelerate(delta := 2.0);",
    );
    let snapshot = run(&[FB_MOTOR, &main]);

    assert_eq!(snapshot.read_as::<f32>("first"), 1.5);
    assert_eq!(snapshot.read_as::<f32>("second"), 3.5);
}

#[test]
fn end_to_end_when_tcpou_methods_called_on_two_instances_then_each_keeps_own_state() {
    let main = main_pou(
        "VAR\n    a : FB_Motor;\n    b : FB_Motor;\n    ra : REAL;\n    rb : REAL;\nEND_VAR",
        "a.SetSpeed(value := 2.0);\nb.SetSpeed(value := 3.0);\nb.Accelerate(1.0);\nra := a.speed;\nrb := b.speed;",
    );
    let snapshot = run(&[FB_MOTOR, &main]);

    assert_eq!(snapshot.read_as::<f32>("ra"), 2.0);
    assert_eq!(snapshot.read_as::<f32>("rb"), 4.0);
}

/// A `MAIN` program with its own method and property, which TwinCAT stores
/// as siblings after the program's `<Implementation>`.
const MAIN_WITH_MEMBERS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1" ProductVersion="3.1.4024.0">
  <POU Name="MAIN" Id="{0d4e8b27-6a19-4c53-9f82-b1e7c3a05d96}" SpecialFunc="None">
    <Declaration><![CDATA[PROGRAM MAIN
VAR
    nCycles : INT;
    nStep : INT := 3;
END_VAR
]]></Declaration>
    <Implementation>
      <ST><![CDATA[nCycles := nCycles + nStep;]]></ST>
    </Implementation>
    <Method Name="ResetCycles" Id="{e5a1c937-4d0b-4f28-86e3-2c9b7f1a0d54}">
      <Declaration><![CDATA[METHOD ResetCycles : BOOL
VAR_INPUT
    bForce : BOOL;
END_VAR
]]></Declaration>
      <Implementation>
        <ST><![CDATA[IF bForce THEN
    nCycles := 0;
END_IF
ResetCycles := bForce;]]></ST>
      </Implementation>
    </Method>
    <Property Name="Cycles" Id="{7b2f9e04-c816-4d3a-a057-f4e1b8d29c63}">
      <Declaration><![CDATA[PROPERTY Cycles : INT
]]></Declaration>
      <Get Name="Get" Id="{1f6d0a83-9e42-4b7c-8d15-a3c9e7f20b46}">
        <Declaration><![CDATA[VAR
END_VAR
]]></Declaration>
        <Implementation>
          <ST><![CDATA[Cycles := nCycles;]]></ST>
        </Implementation>
      </Get>
    </Property>
  </POU>
</TcPlcObject>"#;

// A program's members cannot be called yet, so this shows that reading them
// leaves the program's own body running.
#[test]
fn end_to_end_when_tcpou_program_declares_members_then_body_runs() {
    let snapshot = run(&[MAIN_WITH_MEMBERS]);

    assert_eq!(snapshot.read_as::<i32>("nCycles"), 3);
}
