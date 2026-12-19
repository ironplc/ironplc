//! Tests for reading a TwinCAT task file (`.TcTTO`).

use ironplc_dsl::common::{Library, LibraryElementKind};
use ironplc_dsl::configuration::{ConfigurationDeclaration, ResourceDeclaration};
use ironplc_dsl::core::{FileId, SourceSpan};
use ironplc_dsl::diagnostic::Diagnostic;
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;
use time::Duration;

use crate::parsers::twincat_parser::parse;

/// The task file of AstroBROT's tests project, as TwinCAT writes it.
const PLC_TASK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <Task Name="PlcTask" Id="{7c7c761f-fb84-4898-bda3-5668e2308a7d}">
    <!--CycleTime in micro seconds.-->
    <CycleTime>10000</CycleTime>
    <Priority>20</Priority>
    <PouCall>
      <Name>MAIN</Name>
    </PouCall>
    <TaskFBGuid>{f5fe76a7-7ffb-43e2-908e-8f83a87c6a6c}</TaskFBGuid>
    <Fb_init>{49b9334a-8f02-46a9-98f0-76448480633b}</Fb_init>
    <Fb_exit>{90b28388-d13c-4011-a761-5951efd174a0}</Fb_exit>
    <CycleUpdate>{b92df782-d9c0-4c95-9495-8dbcb386d678}</CycleUpdate>
    <PostCycleUpdate>{495bfd9c-85fc-46ab-9f8d-6c29115ad9b6}</PostCycleUpdate>
    <ObjectProperties />
  </Task>
</TcPlcObject>"#;

fn file_id() -> FileId {
    FileId::from_string("PlcTask.TcTTO")
}

fn read(xml: &str) -> Result<Library, Diagnostic> {
    parse(xml, &file_id(), &CompilerOptions::default())
}

/// A task file whose `<Task>` holds `body`.
fn task_with(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <Task Name="PlcTask" Id="{{00000000-0000-0000-0000-000000000000}}">
    {body}
  </Task>
</TcPlcObject>"#
    )
}

fn configuration(library: &Library) -> &ConfigurationDeclaration {
    match library.elements.as_slice() {
        [LibraryElementKind::ConfigurationDeclaration(configuration)] => configuration,
        other => panic!("expected one configuration, found {other:?}"),
    }
}

fn resource(library: &Library) -> &ResourceDeclaration {
    match configuration(library).resource_decl.as_slice() {
        [resource] => resource,
        other => panic!("expected one resource, found {other:?}"),
    }
}

/// The text of `xml` that `span` covers, which must be in the task file.
fn spanned<'a>(xml: &'a str, span: &SourceSpan) -> &'a str {
    assert_eq!(span.file_id, file_id());
    &xml[span.start..span.end]
}

fn assert_malformed(result: Result<Library, Diagnostic>, message_part: &str) -> Diagnostic {
    let diagnostic = result.expect_err("expected the task file to be rejected");
    assert_eq!(diagnostic.code, Problem::TwinCatMalformed.code());
    assert!(
        diagnostic.primary.message.contains(message_part),
        "message {:?} does not mention {message_part:?}",
        diagnostic.primary.message
    );
    diagnostic
}

#[spec_test(REQ_TTF_sources_002)]
fn parse_when_task_file_then_configuration_named_after_task() {
    let library = read(PLC_TASK).unwrap();

    let configuration = configuration(&library);
    assert_eq!(configuration.name.original(), "PlcTask");
    let resource = resource(&library);
    assert_eq!(resource.name.original(), "PlcTask");
    assert_eq!(resource.resource.original(), "PLC");
    assert_eq!(resource.tasks.len(), 1);
    assert_eq!(resource.tasks[0].name.original(), "PlcTask");
}

#[test]
fn parse_when_task_file_starts_with_byte_order_mark_then_reads_task() {
    let xml = format!("\u{feff}{PLC_TASK}");

    let library = read(&xml).unwrap();

    assert_eq!(resource(&library).tasks[0].name.original(), "PlcTask");
}

#[test]
fn parse_when_task_file_not_well_formed_then_p0006() {
    let diagnostic = read("<TcPlcObject><Task Name=\"PlcTask\"></TcPlcObject>").unwrap_err();

    assert_eq!(diagnostic.code, Problem::XmlMalformed.code());
}

#[test]
fn parse_when_task_has_no_name_then_p0009() {
    let xml = PLC_TASK.replace(r#"Name="PlcTask" "#, "");

    assert_malformed(read(&xml), "'Name'");
}

#[spec_test(REQ_TTF_sources_003)]
fn parse_when_cycle_time_then_interval_in_microseconds() {
    let library = read(PLC_TASK).unwrap();

    let interval = resource(&library).tasks[0].interval.as_ref().unwrap();
    assert_eq!(interval.interval, Duration::milliseconds(10));
}

#[test]
fn parse_when_cycle_time_below_a_millisecond_then_keeps_microseconds() {
    let xml = task_with("<CycleTime>500</CycleTime><Priority>1</Priority>");

    let library = read(&xml).unwrap();

    let interval = resource(&library).tasks[0].interval.as_ref().unwrap();
    assert_eq!(interval.interval, Duration::microseconds(500));
}

#[test]
fn parse_when_cycle_time_zero_then_interval_zero() {
    let xml = task_with("<CycleTime>0</CycleTime><Priority>1</Priority>");

    let library = read(&xml).unwrap();

    let interval = resource(&library).tasks[0].interval.as_ref().unwrap();
    assert_eq!(interval.interval, Duration::ZERO);
}

#[test]
fn parse_when_cycle_time_missing_then_p0009() {
    assert_malformed(read(&task_with("<Priority>1</Priority>")), "'CycleTime'");
}

#[test]
fn parse_when_cycle_time_not_a_number_then_p0009() {
    for value in ["-1", "10ms", "1.5", "+5", "", "99999999999999999999"] {
        let xml = task_with(&format!(
            "<CycleTime>{value}</CycleTime><Priority>1</Priority>"
        ));
        let result = read(&xml);
        assert_eq!(
            result.unwrap_err().code,
            Problem::TwinCatMalformed.code(),
            "CycleTime {value:?}"
        );
    }
}

#[test]
fn parse_when_cycle_time_twice_then_p0009() {
    let xml = task_with("<CycleTime>1</CycleTime><CycleTime>2</CycleTime><Priority>1</Priority>");

    assert_malformed(read(&xml), "more than one 'CycleTime'");
}

#[spec_test(REQ_TTF_sources_004)]
fn parse_when_priority_then_copied_unchanged() {
    let library = read(PLC_TASK).unwrap();

    assert_eq!(resource(&library).tasks[0].priority, 20);
}

#[test]
fn parse_when_priority_zero_or_largest_then_accepted() {
    for value in [0u32, u32::MAX] {
        let xml = task_with(&format!(
            "<CycleTime>1000</CycleTime><Priority>{value}</Priority>"
        ));
        let library = read(&xml).unwrap();
        assert_eq!(resource(&library).tasks[0].priority, value);
    }
}

#[test]
fn parse_when_priority_missing_then_p0009() {
    assert_malformed(
        read(&task_with("<CycleTime>1000</CycleTime>")),
        "'Priority'",
    );
}

#[test]
fn parse_when_priority_not_a_number_then_p0009() {
    for value in ["-1", "high", "4294967296"] {
        let xml = task_with(&format!(
            "<CycleTime>1000</CycleTime><Priority>{value}</Priority>"
        ));
        assert_malformed(read(&xml), "Priority");
    }
}

#[spec_test(REQ_TTF_sources_005)]
fn parse_when_pou_calls_then_program_instances_in_order_with_task() {
    let xml = task_with(
        "<CycleTime>1000</CycleTime><Priority>1</Priority>
         <PouCall><Name>First</Name></PouCall>
         <PouCall><Name>Second</Name></PouCall>",
    );

    let library = read(&xml).unwrap();

    let programs = &resource(&library).programs;
    let names: Vec<(&str, &str, &str)> = programs
        .iter()
        .map(|program| {
            (
                program.name.original().as_str(),
                program.type_name.original().as_str(),
                program.task_name.as_ref().unwrap().original().as_str(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            ("First", "First", "PlcTask"),
            ("Second", "Second", "PlcTask")
        ]
    );
}

#[test]
fn parse_when_no_pou_call_then_task_without_program_instance() {
    let xml = task_with("<CycleTime>1000</CycleTime><Priority>1</Priority>");

    let library = read(&xml).unwrap();

    let resource = resource(&library);
    assert_eq!(resource.tasks.len(), 1);
    assert!(resource.programs.is_empty());
}

#[test]
fn parse_when_pou_call_has_no_name_then_p0009() {
    let xml = task_with("<CycleTime>1000</CycleTime><Priority>1</Priority><PouCall/>");

    assert_malformed(read(&xml), "PouCall is missing required 'Name'");
}

#[spec_test(REQ_TTF_sources_006)]
fn parse_when_unknown_element_then_p0009_naming_it() {
    let xml = task_with(
        "<CycleTime>1000</CycleTime><Priority>1</Priority><ExternalEvent>x</ExternalEvent>",
    );

    let diagnostic = assert_malformed(read(&xml), "'ExternalEvent'");
    assert_eq!(
        &xml[diagnostic.primary.location.start..diagnostic.primary.location.end],
        "<ExternalEvent>x</ExternalEvent>"
    );
}

#[test]
fn parse_when_unknown_attribute_then_p0009_naming_it() {
    let xml = PLC_TASK.replace(r#"Name="PlcTask""#, r#"Name="PlcTask" Watchdog="5""#);

    assert_malformed(read(&xml), "'Watchdog'");
}

#[test]
fn parse_when_unknown_element_in_pou_call_then_p0009_naming_it() {
    let xml = task_with(
        "<CycleTime>1000</CycleTime><Priority>1</Priority>
         <PouCall><Name>MAIN</Name><Instance>x</Instance></PouCall>",
    );

    assert_malformed(read(&xml), "'Instance'");
}

#[test]
fn parse_when_known_elements_and_comments_then_ignored() {
    // PLC_TASK holds every ignored element, the Id attribute and a comment.
    assert!(read(PLC_TASK).is_ok());
}

#[spec_test(REQ_TTF_sources_007)]
fn parse_when_task_file_then_spans_point_into_task_file() {
    let library = read(PLC_TASK).unwrap();

    let resource = resource(&library);
    let task = &resource.tasks[0];
    assert_eq!(spanned(PLC_TASK, &task.name.span), "PlcTask");
    assert_eq!(
        spanned(PLC_TASK, &task.interval.as_ref().unwrap().span),
        "10000"
    );
    let program = &resource.programs[0];
    assert_eq!(spanned(PLC_TASK, &program.name.span), "MAIN");
    assert_eq!(spanned(PLC_TASK, &program.type_name.span), "MAIN");
}

#[test]
fn parse_when_value_invalid_then_label_at_value() {
    let xml = task_with("<CycleTime> soon </CycleTime><Priority>1</Priority>");

    let diagnostic = assert_malformed(read(&xml), "CycleTime 'soon'");
    let location = &diagnostic.primary.location;
    assert_eq!(&xml[location.start..location.end], "soon");
}
