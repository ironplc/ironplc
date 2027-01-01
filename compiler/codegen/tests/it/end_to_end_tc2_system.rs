//! End-to-end tests for the `Tc2_System` compatibility library's
//! `T_MaxString` and `MAX_STRING_LENGTH`
//! (`specs/design/library-interfaces/tc2-system.md`): the bundled library is
//! activated through the real registry, analyzed together with a TwinCAT
//! program under the `twincat` profile, compiled, and run on the VM.

use ironplc_analyzer::stages::analyze_with_library_files;
use ironplc_analyzer::LibraryFiles;
use ironplc_dsl::common::Library;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_parser::parse_program;
use ironplc_sources::libraries::{LibraryName, LibraryRegistry};
use spec_test_macro::spec_test;

use crate::common::{Snapshot, Value};

/// Activates the bundled `Tc2_System`, and `Tc2_Standard` for the string
/// functions as a TwinCAT project references it, analyzes them with `source`
/// under the `twincat` profile, compiles, and runs one scan cycle.
fn run_with_tc2_system(source: &str) -> Snapshot {
    let options = CompilerOptions::from_profile(Profile::TwinCat);
    let loaded = LibraryRegistry::bundled()
        .load(&LibraryName::from("Tc2_System"))
        .expect("bundled Tc2_System must load");
    let mut files = LibraryFiles::new();
    for file in loaded.files {
        files.insert(file, "Tc2_System");
    }
    files.activate_definition("Tc2_Standard");
    let user = parse_program(source, &FileId::default(), &options).unwrap();
    let analyze_input: Vec<&Library> = vec![&loaded.library, &user];
    let (analyzed, context) = analyze_with_library_files(&analyze_input, &files, &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );

    Snapshot::run_analyzed(&analyzed, &context, &options)
}

fn text(s: &str) -> Value {
    Value::Str(s.to_string())
}

#[test]
fn end_to_end_when_t_maxstring_assigned_concatenated_and_returned_then_computes() {
    let snapshot = run_with_tc2_system(
        "FUNCTION F_Greet : T_MaxString
VAR_INPUT
    name : T_MaxString;
END_VAR
F_Greet := CONCAT('Hello, ', name);
END_FUNCTION

PROGRAM main
VAR
    s : T_MaxString;
    t : T_MaxString;
    plain : STRING;
END_VAR
s := 'abc';
t := CONCAT(s, 'def');
t := F_Greet(t);
plain := t;
END_PROGRAM",
    );

    assert_eq!(snapshot.read("s"), text("abc"));
    assert_eq!(snapshot.read("t"), text("Hello, abcdef"));
    assert_eq!(snapshot.read("plain"), text("Hello, abcdef"));
}

/// `SIZEOF(T_MaxString)` is 256: IronPLC gives a `STRING(n)` `n + 1` bytes
/// (`specs/design/pointer-memory-model.md`), and the spec says the page gives
/// no size of its own.
#[test]
fn end_to_end_when_sizeof_t_maxstring_and_max_string_length_then_256_and_255() {
    let snapshot = run_with_tc2_system(
        "PROGRAM main
VAR
    s : T_MaxString;
    type_size : UDINT;
    variable_size : UDINT;
    max_length : UDINT;
END_VAR
type_size := SIZEOF(T_MaxString);
variable_size := SIZEOF(s);
max_length := MAX_STRING_LENGTH;
END_PROGRAM",
    );

    assert_eq!(snapshot.read_as::<u32>("type_size"), 256);
    assert_eq!(snapshot.read_as::<u32>("variable_size"), 256);
    assert_eq!(snapshot.read_as::<u32>("max_length"), 255);
}

/// A `T_MaxString` holds `MAX_STRING_LENGTH` characters: a longer value is cut
/// to 255, where a plain `STRING` under the `twincat` profile holds 80.
#[test]
fn end_to_end_when_value_longer_than_255_then_t_maxstring_holds_255() {
    let hundred = "0123456789".repeat(10);
    let snapshot = run_with_tc2_system(&format!(
        "PROGRAM main
VAR
    a : STRING[100] := '{hundred}';
    t : T_MaxString;
    plain : STRING;
    t_length : INT;
    plain_length : INT;
END_VAR
t := CONCAT(CONCAT(a, a), a);
t_length := LEN(t);
plain := t;
plain_length := LEN(plain);
END_PROGRAM"
    ));

    assert_eq!(snapshot.read_as::<i32>("t_length"), 255);
    assert_eq!(snapshot.read_as::<i32>("plain_length"), 80);
}

/// TwinCAT projects also write the type with its library's name
/// (`specs/design/library-interfaces/tc2-system.md`, *How TcUnit uses them*).
#[test]
fn end_to_end_when_t_maxstring_qualified_by_tc2_system_then_same_type() {
    let snapshot = run_with_tc2_system(
        "PROGRAM main
VAR
    s : Tc2_System.T_MaxString;
    size : UDINT;
END_VAR
s := 'qualified';
size := SIZEOF(s);
END_PROGRAM",
    );

    assert_eq!(snapshot.read("s"), text("qualified"));
    assert_eq!(snapshot.read_as::<u32>("size"), 256);
}

/// `ADSLOGSTR` returns 0, the documented result on success, for every message
/// type (`MSGBOX` included), and leaves its arguments alone. The call is
/// written as TcUnit writes it, with named arguments and the result kept.
#[test]
fn end_to_end_when_adslogstr_called_then_returns_zero_and_changes_nothing() {
    let snapshot = run_with_tc2_system(
        "PROGRAM main
VAR
    format : T_MaxString := 'Test %s finished';
    argument : T_MaxString := 'A';
    error_result : DINT := -1;
    box_result : DINT := -1;
    positional_result : DINT := -1;
END_VAR
error_result := ADSLOGSTR(msgCtrlMask := ADSLOG_MSGTYPE_ERROR,
                          msgFmtStr := format,
                          strArg := argument);
box_result := ADSLOGSTR(msgCtrlMask := ADSLOG_MSGTYPE_ERROR OR ADSLOG_MSGTYPE_MSGBOX,
                        msgFmtStr := 'Message box: %s',
                        strArg := 'B');
positional_result := ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'Hint', '');
END_PROGRAM",
    );

    assert_eq!(snapshot.read_as::<i32>("error_result"), 0);
    assert_eq!(snapshot.read_as::<i32>("box_result"), 0);
    assert_eq!(snapshot.read_as::<i32>("positional_result"), 0);
    assert_eq!(snapshot.read("format"), text("Test %s finished"));
    assert_eq!(snapshot.read("argument"), text("A"));
}

/// A host that never reads the messages, as here, stops nothing: the program
/// logs on past the 128 messages the library keeps.
#[spec_test(REQ_TC_codegen_001)]
fn end_to_end_when_adslogstr_called_more_than_buffer_holds_then_returns_zero() {
    let snapshot = run_with_tc2_system(
        "PROGRAM main
VAR
    i : DINT;
    failures : DINT;
    logged : UDINT;
    latest : STRING[255];
    oldest : STRING[255];
END_VAR
FOR i := 1 TO 300 DO
    IF i = 300 THEN
        failures := failures + ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'last', '');
    ELSIF i = 173 THEN
        failures := failures + ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'first kept', '');
    ELSE
        failures := failures + ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'other', '');
    END_IF;
END_FOR;
logged := __LOG_COUNT;
latest := __LOG_TEXT[299 MOD 128];
oldest := __LOG_TEXT[172 MOD 128];
END_PROGRAM",
    );

    assert_eq!(snapshot.read_as::<i32>("failures"), 0);
    assert_eq!(snapshot.read_as::<u32>("logged"), 300);
    assert_eq!(snapshot.read("latest"), text("last"));
    assert_eq!(snapshot.read("oldest"), text("first kept"));
}

/// The seven message types have the documented values, are `DWORD`s that OR
/// together, and compare with a `DWORD` as TcUnit's message queue does.
#[test]
fn end_to_end_when_adslog_msgtype_constants_read_then_documented_values() {
    let snapshot = run_with_tc2_system(
        "PROGRAM main
VAR
    hint : DWORD;
    warn : DWORD;
    error : DWORD;
    log : DWORD;
    msgbox : DWORD;
    resource_type : DWORD;
    string_type : DWORD;
    combined : DWORD;
    mask : DWORD := 16#04;
    is_error : BOOL;
END_VAR
hint := ADSLOG_MSGTYPE_HINT;
warn := ADSLOG_MSGTYPE_WARN;
error := ADSLOG_MSGTYPE_ERROR;
log := ADSLOG_MSGTYPE_LOG;
msgbox := ADSLOG_MSGTYPE_MSGBOX;
resource_type := ADSLOG_MSGTYPE_RESOURCE;
string_type := ADSLOG_MSGTYPE_STRING;
combined := ADSLOG_MSGTYPE_ERROR OR ADSLOG_MSGTYPE_MSGBOX;
is_error := mask = ADSLOG_MSGTYPE_ERROR;
END_PROGRAM",
    );

    assert_eq!(snapshot.read_as::<u32>("hint"), 0x01);
    assert_eq!(snapshot.read_as::<u32>("warn"), 0x02);
    assert_eq!(snapshot.read_as::<u32>("error"), 0x04);
    assert_eq!(snapshot.read_as::<u32>("log"), 0x10);
    assert_eq!(snapshot.read_as::<u32>("msgbox"), 0x20);
    assert_eq!(snapshot.read_as::<u32>("resource_type"), 0x40);
    assert_eq!(snapshot.read_as::<u32>("string_type"), 0x80);
    assert_eq!(snapshot.read_as::<u32>("combined"), 0x24);
    assert_eq!(snapshot.read("is_error"), Value::Bool(true));
}
