//! End-to-end tests for the `ST_LibVersion` data type of the `Tc2_BuiltIns`
//! compatibility library.
//!
//! Pins the runtime test vectors of the clean-room specification
//! (`specs/design/library-interfaces/tc2-builtins.md`): the bundled library
//! is activated through the real registry, merged ahead of user source,
//! analyzed, compiled, and run on the VM.

use ironplc_analyzer::stages::analyze;
use ironplc_dsl::common::Library;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_sources::libraries::{LibraryName, LibraryRegistry};

use crate::common::{Snapshot, Value};

/// Activates the bundled `Tc2_BuiltIns`, analyzes it merged ahead of
/// `source` (TwinCAT dialect), compiles, and runs one scan cycle.
fn run_with_tc2_builtins(source: &str) -> Snapshot {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let compat = LibraryRegistry::bundled()
        .load(&LibraryName::from("Tc2_BuiltIns"))
        .expect("bundled Tc2_BuiltIns must load")
        .library;
    let user = parse_program(source, &FileId::default(), &options).unwrap();
    let analyze_input: Vec<&Library> = vec![&compat, &user];
    let (analyzed, context) = analyze(&analyze_input, &options).unwrap();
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
    Members::of(&run_with_tc2_builtins(&source))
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
        Members::of(&run_with_tc2_builtins(&source)),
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
