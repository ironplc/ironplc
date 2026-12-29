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
