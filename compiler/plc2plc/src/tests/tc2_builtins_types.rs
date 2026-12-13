//! Round-tripping of user source that uses the `Tc2_BuiltIns` data type
//! `ST_LibVersion`.
//!
//! The compatibility-library mechanism must leave user source untouched
//! (`REQ-CL-plc2plc-001`): a variable of the type and its structure
//! initializer render back under the vendor names, and no library
//! declaration is ever emitted as user source. See
//! specs/design/library-interfaces/tc2-builtins.md.

use super::common::*;

#[test]
fn write_to_string_when_source_uses_st_lib_version_then_round_trips() {
    let source = "
VAR_GLOBAL CONSTANT
    stLibVersion : ST_LibVersion := (iMajor := 0, iMinor := 5, iBuild := 0, iRevision := 0, nFlags := 1, sVersion := '0.5.0');
END_VAR
PROGRAM main
VAR
    current : ST_LibVersion;
END_VAR
current := stLibVersion;
current.iBuild := 1;
END_PROGRAM
";
    let rendered = assert_round_trips(source, &CompilerOptions::from_dialect(Dialect::TwinCat));

    // `Id` equality is case-insensitive, so the round trip alone does not
    // pin the spelling: these check the vendor casing survives verbatim.
    for name in ["ST_LibVersion", "iMajor", "nFlags", "sVersion"] {
        assert!(
            rendered.contains(name),
            "rendered source must keep {name}:\n{rendered}"
        );
    }
    // Nothing of the library declaration leaks into rendered user source.
    assert!(!rendered.contains("STRUCT"));
}
