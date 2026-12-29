//! Round-tripping of user source that calls the `Tc2_Utilities` library
//! functions.
//!
//! The compatibility-library mechanism must leave user source untouched
//! (`REQ-CL-plc2plc-001`): calls to `LREAL_TO_FMTSTR`, the `*_TO_HEXSTR`
//! functions and the string functions render back under the exact vendor
//! names — including formal (named) argument passing with the vendor's
//! documented parameter names — and no library declaration is ever emitted
//! as user source. See
//! specs/design/library-interfaces/tc2-utilities.md.

use super::common::*;

#[test]
fn write_to_string_when_source_calls_lreal_to_fmtstr_then_round_trips() {
    let source = "
PROGRAM main
VAR
    measured : LREAL;
    display : STRING;
END_VAR
display := LREAL_TO_FMTSTR(measured, 2, TRUE);
display := LREAL_TO_FMTSTR(in := measured, iPrecision := 3, bRound := FALSE);
END_PROGRAM
";
    let rendered = assert_round_trips(source, &CompilerOptions::default());

    // `Id` equality is case-insensitive, so the round trip alone does not
    // pin the spelling: these check the vendor casing survives verbatim.
    for name in ["LREAL_TO_FMTSTR", "iPrecision", "bRound"] {
        assert!(
            rendered.contains(name),
            "rendered source must keep {name}:\n{rendered}"
        );
    }
    // Nothing of the library implementation leaks into rendered user source.
    assert!(!rendered.contains("__TRUNC"));
    assert!(!rendered.contains("0123456789"));
}

#[test]
fn write_to_string_when_source_calls_hexstr_functions_then_round_trips() {
    let source = "
PROGRAM main
VAR
    b : BYTE;
    w : WORD;
    d : DWORD;
    l : LWORD;
    display : STRING;
END_VAR
display := CONCAT(STR1 := '0x', STR2 := BYTE_TO_HEXSTR(in := b, iPrecision := 2, bLoCase := FALSE));
display := WORD_TO_HEXSTR(in := w, iPrecision := 4, bLoCase := TRUE);
display := DWORD_TO_HEXSTR(d, 8, FALSE);
display := LWORD_TO_HEXSTR(in := l, iPrecision := 16, bLoCase := FALSE);
END_PROGRAM
";
    let rendered = assert_round_trips(source, &CompilerOptions::default());

    for name in [
        "BYTE_TO_HEXSTR",
        "WORD_TO_HEXSTR",
        "DWORD_TO_HEXSTR",
        "LWORD_TO_HEXSTR",
        "iPrecision",
        "bLoCase",
    ] {
        assert!(
            rendered.contains(name),
            "rendered source must keep {name}:\n{rendered}"
        );
    }
    // Nothing of the library implementation leaks into rendered user source.
    assert!(!rendered.contains("0123456789ABCDEF"));
}

#[test]
fn write_to_string_when_source_calls_string_functions_by_name_then_round_trips() {
    let source = "
PROGRAM main
VAR
    name : STRING;
END_VAR
name := F_LTrim(in := F_RTrim(in := name));
name := F_ToLCase(in := name);
name := F_ToUCase(name);
END_PROGRAM
";
    let rendered = assert_round_trips(source, &CompilerOptions::default());

    // `Id` equality is case-insensitive, so the round trip alone does not
    // pin the spelling: these check the vendor casing survives verbatim.
    for name in ["F_LTrim", "F_RTrim", "F_ToLCase", "F_ToUCase"] {
        assert!(
            rendered.contains(name),
            "rendered source must keep {name}:\n{rendered}"
        );
    }
}
