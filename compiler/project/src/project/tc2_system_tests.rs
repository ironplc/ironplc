//! Tests that the `Tc2_System` function `ADSLOGSTR` and the
//! `ADSLOG_MSGTYPE_*` constants resolve exactly when the library is
//! activated (`specs/design/library-interfaces/tc2-system.md`).

use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use ironplc_sources::LibraryName;

use super::{MemoryBackedProject, Project};

/// Analyzes `source` with `Tc2_System` activated when `activate` is set,
/// and returns the diagnostics. The extensions are the ones `Tc2_System`'s
/// declarations use.
fn semantic(source: &str, activate: bool) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    let mut project = MemoryBackedProject::new(CompilerOptions {
        allow_qualified_names: true,
        allow_top_level_var_global: true,
        allow_constant_initializer_expressions: true,
        allow_constant_type_params: true,
        ..CompilerOptions::default()
    });
    if activate {
        project.set_activated_libraries(vec![LibraryName::from("Tc2_System")]);
    }
    project.add_source(FileId::from_string("main.st"), source.to_owned());
    project.semantic()
}

/// A call as TcUnit's message queue writes it.
const LOG: &str = "PROGRAM main
VAR
    result : DINT;
END_VAR
    result := ADSLOGSTR(msgCtrlMask := ADSLOG_MSGTYPE_ERROR OR ADSLOG_MSGTYPE_HINT,
                        msgFmtStr := 'Test %s',
                        strArg := 'A');
END_PROGRAM";

#[test]
fn semantic_when_tc2_system_activated_then_adslogstr_and_message_types_resolve() {
    let result = semantic(LOG, true);
    assert!(
        result.is_empty(),
        "expected clean analysis, got: {result:?}"
    );
}

#[test]
fn semantic_when_tc2_system_not_activated_then_adslogstr_and_message_types_undeclared() {
    // Dormant by default: the names are undeclared without activation.
    let result = semantic(LOG, false);
    assert!(
        result
            .iter()
            .any(|d| d.code == Problem::FunctionCallUndeclared.code()),
        "expected P4017 for ADSLOGSTR, got: {result:?}"
    );
    assert!(
        result
            .iter()
            .any(|d| d.code == Problem::VariableUndefined.code()),
        "expected P4007 for the message types, got: {result:?}"
    );
}
