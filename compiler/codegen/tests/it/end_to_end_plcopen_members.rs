//! End-to-end tests of METHOD and PROPERTY declarations read from PLCopen
//! XML: the reader builds them from the CODESYS vendor data in a POU's
//! `<addData>`, and the program is compiled and run under the CODESYS
//! dialect.
//!
//! The documents have the shape CODESYS and TwinCAT export:
//! - each member in its own `<data>` element, in document order;
//! - an `ObjectId` on members;
//! - an `InterfaceAsPlainText` copy of each declaration;
//! - an empty `<addData />` inside members;
//! - an access modifier in the method interface's `<addData>`;
//! - the POU's own `interfaceasplaintext` and `objectid` data after its
//!   members.
//!
//! The reader must read the members and ignore the rest.
//!
//! The namespace is TC6 2.01, the version IronPLC reads.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_sources::parsers::xml_parser;

use crate::common::Snapshot;

/// Wraps `pous` in a project as CODESYS exports one.
fn project(pous: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<project xmlns="http://www.plcopen.org/xml/tc6_0201">
  <fileHeader companyName="" productName="CODESYS" productVersion="CODESYS V3.5 SP19" creationDateTime="2026-01-01T00:00:00" />
  <contentHeader name="Members.project" modificationDateTime="2026-01-01T00:00:00">
    <coordinateInfo>
      <fbd><scaling x="1" y="1" /></fbd>
      <ld><scaling x="1" y="1" /></ld>
      <sfc><scaling x="1" y="1" /></sfc>
    </coordinateInfo>
  </contentHeader>
  <types>
    <dataTypes />
    <pous>
{pous}
    </pous>
  </types>
  <instances>
    <configurations />
  </instances>
</project>"#
    )
}

/// Reads `xml` under the CODESYS dialect, then compiles and runs it for one
/// scan.
fn run(xml: &str) -> Snapshot {
    let options = CompilerOptions::from_dialect(Dialect::Codesys);
    let library = xml_parser::parse(xml, &FileId::default(), &options).unwrap();
    let (library, context) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
    Snapshot::run_analyzed(&library, &context, &options)
}

/// A function block whose `Add` method has an input, a local and a result,
/// and whose `Clamp` method is PRIVATE. Nothing calls `Clamp`: a call of a
/// block's own method by its bare name is not supported yet (P9999).
const COUNTER_BLOCK: &str = r#"
      <pou name="FB_Counter" pouType="functionBlock">
        <interface>
          <outputVars>
            <variable name="count">
              <type><INT /></type>
            </variable>
          </outputVars>
        </interface>
        <body>
          <ST>
            <xhtml xmlns="http://www.w3.org/1999/xhtml" />
          </ST>
        </body>
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="Add" ObjectId="0b6f6a0e-6d43-4c8e-9a51-2f1e8f0c7a11">
              <interface>
                <returnType>
                  <INT />
                </returnType>
                <inputVars>
                  <variable name="n">
                    <type><INT /></type>
                  </variable>
                </inputVars>
                <localVars>
                  <variable name="before">
                    <type><INT /></type>
                  </variable>
                </localVars>
              </interface>
              <body>
                <ST>
                  <xhtml xmlns="http://www.w3.org/1999/xhtml">before := count;
count := before + n;
Add := count;</xhtml>
                </ST>
              </body>
              <InterfaceAsPlainText>
                <xhtml xmlns="http://www.w3.org/1999/xhtml">METHOD Add : INT
VAR_INPUT
	n : INT;
END_VAR
VAR
	before : INT;
END_VAR
</xhtml>
              </InterfaceAsPlainText>
              <addData />
            </Method>
          </data>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="Clamp" ObjectId="5d2c1b7e-3f88-4a09-b6c4-8e1a9d0f2b33">
              <interface>
                <returnType>
                  <INT />
                </returnType>
                <inputVars>
                  <variable name="value">
                    <type><INT /></type>
                  </variable>
                </inputVars>
                <addData>
                  <data name="http://www.3s-software.com/plcopenxml/accessmodifiers" handleUnknown="implementation">
                    <AccessModifiers Private="true" />
                  </data>
                </addData>
              </interface>
              <body>
                <ST>
                  <xhtml xmlns="http://www.w3.org/1999/xhtml">Clamp := MIN(value, 100);</xhtml>
                </ST>
              </body>
              <InterfaceAsPlainText>
                <xhtml xmlns="http://www.w3.org/1999/xhtml">METHOD PRIVATE Clamp : INT
VAR_INPUT
	value : INT;
END_VAR
</xhtml>
              </InterfaceAsPlainText>
              <addData />
            </Method>
          </data>
          <data name="http://www.3s-software.com/plcopenxml/interfaceasplaintext" handleUnknown="implementation">
            <InterfaceAsPlainText>
              <xhtml xmlns="http://www.w3.org/1999/xhtml">FUNCTION_BLOCK FB_Counter
VAR_OUTPUT
	count : INT;
END_VAR
</xhtml>
            </InterfaceAsPlainText>
          </data>
          <data name="http://www.3s-software.com/plcopenxml/objectid" handleUnknown="discard">
            <ObjectId>7e4a2c19-9b05-4d6f-8c3a-1f2e3d4c5b6a</ObjectId>
          </data>
        </addData>
      </pou>"#;

/// A program named `main` with `vars` as its local variables and `body` as
/// its statements.
fn program(vars: &str, body: &str) -> String {
    format!(
        r#"
      <pou name="main" pouType="program">
        <interface>
          <localVars>
{vars}
          </localVars>
        </interface>
        <body>
          <ST>
            <xhtml xmlns="http://www.w3.org/1999/xhtml">{body}</xhtml>
          </ST>
        </body>
      </pou>"#
    )
}

/// A local variable of `type_name`, an elementary type or a function block.
fn variable(name: &str, type_name: &str) -> String {
    let ty = match type_name {
        "INT" | "REAL" | "BOOL" => format!("<{type_name} />"),
        block => format!(r#"<derived name="{block}" />"#),
    };
    format!(r#"            <variable name="{name}"><type>{ty}</type></variable>"#)
}

// The baseline the other tests rely on: an instance of a block from the
// same document, which a `<derived>` type names, is compiled and runs.
#[test]
fn end_to_end_when_plcopen_block_has_no_members_then_instance_runs() {
    let block = r#"
      <pou name="FB_Plain" pouType="functionBlock">
        <interface>
          <inputVars>
            <variable name="step">
              <type><INT /></type>
            </variable>
          </inputVars>
          <outputVars>
            <variable name="count">
              <type><INT /></type>
            </variable>
          </outputVars>
        </interface>
        <body>
          <ST>
            <xhtml xmlns="http://www.w3.org/1999/xhtml">count := count + step;</xhtml>
          </ST>
        </body>
      </pou>"#;
    let vars = [variable("f", "FB_Plain"), variable("r", "INT")].join("\n");
    let main = program(&vars, "f(step := 3);\nf(step := 4);\nr := f.count;");
    let snapshot = run(&project(&format!("{block}{main}")));

    assert_eq!(snapshot.read_as::<i32>("r"), 7);
}

#[test]
fn end_to_end_when_plcopen_method_has_input_local_and_result_then_runs() {
    let vars = [
        variable("counter", "FB_Counter"),
        variable("r1", "INT"),
        variable("r2", "INT"),
        variable("total", "INT"),
    ]
    .join("\n");
    let main = program(
        &vars,
        "r1 := counter.Add(3);\nr2 := counter.Add(4);\ntotal := counter.count;",
    );
    let snapshot = run(&project(&format!("{COUNTER_BLOCK}{main}")));

    assert_eq!(snapshot.read_as::<i32>("r1"), 3);
    assert_eq!(snapshot.read_as::<i32>("r2"), 7);
    assert_eq!(snapshot.read_as::<i32>("total"), 7);
}

#[test]
fn end_to_end_when_plcopen_method_called_from_two_instances_then_each_keeps_own_state() {
    let vars = [
        variable("a", "FB_Counter"),
        variable("b", "FB_Counter"),
        variable("ra", "INT"),
        variable("rb", "INT"),
    ]
    .join("\n");
    let main = program(
        &vars,
        "a.Add(2);\nb.Add(40);\nb.Add(50);\nra := a.count;\nrb := b.count;",
    );
    let snapshot = run(&project(&format!("{COUNTER_BLOCK}{main}")));

    assert_eq!(snapshot.read_as::<i32>("ra"), 2);
    assert_eq!(snapshot.read_as::<i32>("rb"), 90);
}

/// A function block named `name` whose `Reset` method sets its output
/// `code` to `code`.
fn block_with_reset(name: &str, code: i32) -> String {
    format!(
        r#"
      <pou name="{name}" pouType="functionBlock">
        <interface>
          <outputVars>
            <variable name="code">
              <type><INT /></type>
            </variable>
          </outputVars>
        </interface>
        <body>
          <ST>
            <xhtml xmlns="http://www.w3.org/1999/xhtml" />
          </ST>
        </body>
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="Reset" ObjectId="00000000-0000-0000-0000-00000000000{code}">
              <interface />
              <body>
                <ST>
                  <xhtml xmlns="http://www.w3.org/1999/xhtml">code := {code};</xhtml>
                </ST>
              </body>
              <addData />
            </Method>
          </data>
        </addData>
      </pou>"#
    )
}

#[test]
fn end_to_end_when_two_plcopen_blocks_declare_same_method_then_each_runs_its_own() {
    let vars = [
        variable("a", "FB_A"),
        variable("b", "FB_B"),
        variable("ra", "INT"),
        variable("rb", "INT"),
    ]
    .join("\n");
    let main = program(
        &vars,
        "a.Reset();\nb.Reset();\nra := a.code;\nrb := b.code;",
    );
    let pous = format!(
        "{}{}{main}",
        block_with_reset("FB_A", 1),
        block_with_reset("FB_B", 2)
    );
    let snapshot = run(&project(&pous));

    assert_eq!(snapshot.read_as::<i32>("ra"), 1);
    assert_eq!(snapshot.read_as::<i32>("rb"), 2);
}

/// A function block with a `Rpm` PROPERTY, whose accessors have the empty
/// `<interface />` CODESYS exports, and a `SetSpeed` method.
const MOTOR_BLOCK: &str = r#"
      <pou name="FB_Motor" pouType="functionBlock">
        <interface>
          <outputVars>
            <variable name="speed">
              <type><REAL /></type>
            </variable>
          </outputVars>
          <localVars>
            <variable name="_rpm">
              <type><INT /></type>
            </variable>
          </localVars>
        </interface>
        <body>
          <ST>
            <xhtml xmlns="http://www.w3.org/1999/xhtml" />
          </ST>
        </body>
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="SetSpeed" ObjectId="3c9d8e7f-6a5b-4c3d-2e1f-0a9b8c7d6e5f">
              <interface>
                <inputVars>
                  <variable name="value">
                    <type><REAL /></type>
                  </variable>
                </inputVars>
              </interface>
              <body>
                <ST>
                  <xhtml xmlns="http://www.w3.org/1999/xhtml">speed := value;</xhtml>
                </ST>
              </body>
              <addData />
            </Method>
          </data>
          <data name="http://www.3s-software.com/plcopenxml/property" handleUnknown="implementation">
            <Property name="Rpm" ObjectId="9f8e7d6c-5b4a-4392-8170-6f5e4d3c2b1a">
              <interface>
                <returnType>
                  <INT />
                </returnType>
              </interface>
              <GetAccessor>
                <interface />
                <body>
                  <ST>
                    <xhtml xmlns="http://www.w3.org/1999/xhtml">Rpm := _rpm;</xhtml>
                  </ST>
                </body>
                <InterfaceAsPlainText>
                  <xhtml xmlns="http://www.w3.org/1999/xhtml">VAR
END_VAR
</xhtml>
                </InterfaceAsPlainText>
                <addData />
              </GetAccessor>
              <SetAccessor>
                <interface />
                <body>
                  <ST>
                    <xhtml xmlns="http://www.w3.org/1999/xhtml">_rpm := Rpm;</xhtml>
                  </ST>
                </body>
                <InterfaceAsPlainText>
                  <xhtml xmlns="http://www.w3.org/1999/xhtml">VAR
END_VAR
</xhtml>
                </InterfaceAsPlainText>
                <addData />
              </SetAccessor>
              <InterfaceAsPlainText>
                <xhtml xmlns="http://www.w3.org/1999/xhtml">PROPERTY Rpm : INT</xhtml>
              </InterfaceAsPlainText>
              <addData />
            </Property>
          </data>
        </addData>
      </pou>"#;

// The accessors are not compiled yet (nothing can call a property), so this
// shows that reading the property leaves the block's method and outputs
// working.
#[test]
fn end_to_end_when_plcopen_block_declares_property_then_method_and_outputs_work() {
    let vars = [variable("m", "FB_Motor"), variable("x", "REAL")].join("\n");
    let main = program(&vars, "m.SetSpeed(1.5);\nx := m.speed;");
    let snapshot = run(&project(&format!("{MOTOR_BLOCK}{main}")));

    assert_eq!(snapshot.read_as::<f32>("x"), 1.5);
}

#[test]
fn end_to_end_when_plcopen_method_body_is_empty_then_call_changes_nothing() {
    let block = r#"
      <pou name="FB_Idle" pouType="functionBlock">
        <interface>
          <outputVars>
            <variable name="n">
              <type><INT /></type>
            </variable>
          </outputVars>
        </interface>
        <body>
          <ST>
            <xhtml xmlns="http://www.w3.org/1999/xhtml">n := 5;</xhtml>
          </ST>
        </body>
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="Noop" ObjectId="1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d">
              <interface />
              <body>
                <ST>
                  <xhtml xmlns="http://www.w3.org/1999/xhtml" />
                </ST>
              </body>
              <addData />
            </Method>
          </data>
        </addData>
      </pou>"#;
    let vars = [variable("f", "FB_Idle"), variable("r", "INT")].join("\n");
    // The block's own body sets `n`; the method's empty body leaves it.
    let main = program(&vars, "f();\nf.Noop();\nr := f.n;");
    let snapshot = run(&project(&format!("{block}{main}")));

    assert_eq!(snapshot.read_as::<i32>("r"), 5);
}

// A program's members cannot be called yet, so this shows that reading them
// leaves the program's own body running.
#[test]
fn end_to_end_when_plcopen_program_declares_members_then_body_runs() {
    let main = r#"
      <pou name="main" pouType="program">
        <interface>
          <localVars>
            <variable name="total">
              <type><INT /></type>
            </variable>
          </localVars>
        </interface>
        <body>
          <ST>
            <xhtml xmlns="http://www.w3.org/1999/xhtml">total := total + 2;</xhtml>
          </ST>
        </body>
        <addData>
          <data name="http://www.3s-software.com/plcopenxml/method" handleUnknown="implementation">
            <Method name="Reset" ObjectId="6b5a4c3d-2e1f-4a0b-9c8d-7e6f5a4b3c2d">
              <interface />
              <body>
                <ST>
                  <xhtml xmlns="http://www.w3.org/1999/xhtml">total := 0;</xhtml>
                </ST>
              </body>
              <addData />
            </Method>
          </data>
          <data name="http://www.3s-software.com/plcopenxml/property" handleUnknown="implementation">
            <Property name="Count" ObjectId="2d3c4b5a-6f7e-4d8c-9b0a-1e2f3d4c5b6a">
              <interface>
                <returnType>
                  <INT />
                </returnType>
              </interface>
              <GetAccessor>
                <interface />
                <body>
                  <ST>
                    <xhtml xmlns="http://www.w3.org/1999/xhtml">Count := total;</xhtml>
                  </ST>
                </body>
                <addData />
              </GetAccessor>
              <addData />
            </Property>
          </data>
        </addData>
      </pou>"#;
    let snapshot = run(&project(main));

    assert_eq!(snapshot.read_as::<i32>("total"), 2);
}
