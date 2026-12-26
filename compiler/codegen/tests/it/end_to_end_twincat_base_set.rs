//! End-to-end tests for the `ST_LibVersion` data type and `BOOL_TO_STRING`,
//! which the `twincat` base set's ST sources declare.
//!
//! Pins the runtime test vectors of the clean-room specification
//! (`specs/design/library-interfaces/tc2-builtins.md`): the `twincat`
//! profile selects the base set, whose sources are analyzed ahead of user
//! source, compiled, and run on the VM.

use ironplc_analyzer::stages::analyze;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_parser::parse_program;

use crate::common::{Snapshot, Value};

/// Analyzes `source` with the `twincat` profile, compiles, and runs one
/// scan cycle.
fn run_with_twincat_base_set(source: &str) -> Snapshot {
    let options = CompilerOptions::from_profile(Profile::TwinCat);
    let user = parse_program(source, &FileId::default(), &options).unwrap();
    let (analyzed, context) = analyze(&[&user], &options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );

    Snapshot::run_analyzed(&analyzed, &context, &options)
}

/// The members of an `ST_LibVersion`, read back in declaration order.
#[derive(Debug, PartialEq)]
struct Members {
    major: u32,
    minor: u32,
    build: u32,
    revision: u32,
    flags: u32,
    version: String,
}

impl Members {
    fn of(snapshot: &Snapshot) -> Self {
        Members {
            major: snapshot.read_as::<u32>("m0"),
            minor: snapshot.read_as::<u32>("m1"),
            build: snapshot.read_as::<u32>("m2"),
            revision: snapshot.read_as::<u32>("m3"),
            flags: snapshot.read_as::<u32>("m4"),
            version: match snapshot.read("m5") {
                Value::Str(text) => text,
                other => panic!("m5 must read as a string, got {other:?}"),
            },
        }
    }
}

/// Declarations and statements that copy every member of `v`, in
/// declaration order, into `m0`..`m5`.
const READ_BACK_VARS: &str = "m0, m1, m2, m3 : UINT; m4 : DWORD; m5 : STRING[23];";
const READ_BACK: &str = "m0 := v.iMajor; m1 := v.iMinor; m2 := v.iBuild; \
     m3 := v.iRevision; m4 := v.nFlags; m5 := v.sVersion;";

/// Runs a program that declares `v : ST_LibVersion`, executes `body`, then
/// reads every member back.
fn lib_version_members(body: &str) -> Members {
    let source = format!(
        "PROGRAM main
VAR
    v : ST_LibVersion;
    {READ_BACK_VARS}
END_VAR
    {body}
    {READ_BACK}
END_PROGRAM
"
    );
    Members::of(&run_with_twincat_base_set(&source))
}

#[test]
fn end_to_end_when_st_lib_version_not_assigned_then_members_take_type_defaults() {
    assert_eq!(
        lib_version_members(""),
        Members {
            major: 0,
            minor: 0,
            build: 0,
            revision: 0,
            flags: 0,
            version: String::new(),
        }
    );
}

#[test]
fn end_to_end_when_st_lib_version_members_assigned_then_read_back() {
    let members = lib_version_members(
        "v.iMajor := 1; v.iMinor := 2; v.iBuild := 3; v.iRevision := 4; \
         v.nFlags := 1; v.sVersion := '1.2.3.4';",
    );
    assert_eq!(
        members,
        Members {
            major: 1,
            minor: 2,
            build: 3,
            revision: 4,
            flags: 1,
            version: "1.2.3.4".to_owned(),
        }
    );
}

/// The global constant a TwinCAT library declares for its own version,
/// with AstroBROT's exact structure initializer.
#[test]
fn end_to_end_when_st_lib_version_global_constant_initialized_then_members_read_back() {
    let source = format!(
        "VAR_GLOBAL CONSTANT
    v : ST_LibVersion := (
        iMajor := 0, iMinor := 5, iBuild := 0, iRevision := 0,
        nFlags := 1, sVersion := '0.5.0');
END_VAR
PROGRAM main
VAR
    {READ_BACK_VARS}
END_VAR
    {READ_BACK}
END_PROGRAM
"
    );
    assert_eq!(
        Members::of(&run_with_twincat_base_set(&source)),
        Members {
            major: 0,
            minor: 5,
            build: 0,
            revision: 0,
            flags: 1,
            version: "0.5.0".to_owned(),
        }
    );
}

#[test]
fn end_to_end_when_bool_to_string_then_true_and_false_text() {
    let snapshot = run_with_twincat_base_set(
        "PROGRAM main VAR t : STRING; f : STRING; END_VAR \
         t := BOOL_TO_STRING(TRUE); f := BOOL_TO_STRING(FALSE); END_PROGRAM",
    );

    assert_eq!(snapshot.read("t"), Value::Str("TRUE".to_string()));
    assert_eq!(snapshot.read("f"), Value::Str("FALSE".to_string()));
}

/// under the `twincat` profile, `TRUNC` of a `REAL` is
/// a `DINT` and `EXPT` of integers is an `LREAL`.
#[spec_test_macro::spec_test(REQ_BSD_codegen_004)]
fn end_to_end_when_twincat_trunc_and_expt_then_twincat_result_types() {
    let snapshot = run_with_twincat_base_set(
        "PROGRAM main VAR d : DINT; n : DINT; x : LREAL; r : REAL := 2.7; m : REAL := -2.7; END_VAR \
         d := TRUNC(r); n := TRUNC(m); x := EXPT(2, 10); END_PROGRAM",
    );

    assert_eq!(snapshot.read_as::<i32>("d"), 2);
    assert_eq!(snapshot.read_as::<i32>("n"), -2);
    assert_eq!(snapshot.read_as::<f64>("x"), 1024.0);
}

/// A call of an entry converts its arguments to the entry's input types and
/// its result to the entry's return type, as assignments would: `EXPT`'s
/// `REAL` base becomes an `LREAL` before it is raised, and `TRUNC`'s `DINT`
/// result is widened where it is stored at an `LINT`.
#[spec_test_macro::spec_test(REQ_BSD_codegen_001)]
fn end_to_end_when_twincat_entry_called_then_converts_at_declared_types() {
    let snapshot = run_with_twincat_base_set(
        "PROGRAM main VAR r : REAL := 1.1; t : REAL := 2.7; x : LREAL; l : LINT; END_VAR \
         x := EXPT(r, 2); l := TRUNC(t); END_PROGRAM",
    );

    let widened = f64::from(1.1f32);
    assert!((snapshot.read_as::<f64>("x") - widened * widened).abs() < 1e-12);
    assert_eq!(snapshot.read_as::<i64>("l"), 2);
}
