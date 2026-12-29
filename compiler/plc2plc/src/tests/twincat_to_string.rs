//! Round-tripping of user source that calls `TO_STRING`, an overload the
//! `twincat` base set declares (ADR-0094).
//!
//! The analyzer writes the call as a call of the implementation its argument
//! selects, but the source is rendered as the program wrote it.

use super::common::*;

#[test]
fn write_to_string_when_source_calls_to_string_then_round_trips() {
    let source = "
PROGRAM main
VAR
    n : UINT;
    s : STRING;
END_VAR
s := TO_STRING(n);
s := TO_STRING(342);
END_PROGRAM
";
    let rendered = assert_round_trips(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
    assert!(rendered.contains("TO_STRING ( n )"), "{rendered}");
    assert!(!rendered.contains("UINT_TO_STRING"), "{rendered}");
}
