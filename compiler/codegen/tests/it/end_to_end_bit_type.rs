//! The `BIT` data type (`--allow-bit-type`) end to end: a `BIT` is stored as a
//! `BOOL` (REQ-BIT-codegen-001), so a structure member and a function block's
//! variable keep what is written to them.

use ironplc_parser::options::{CompilerOptions, Dialect};
use spec_test_macro::spec_test;

use crate::common::Snapshot;

#[spec_test(REQ_BIT_codegen_001)]
fn end_to_end_when_bit_members_written_then_read_back() {
    let source = "
TYPE Flags : STRUCT ready : BIT; busy : BIT; count : INT; END_STRUCT; END_TYPE
FUNCTION_BLOCK Latch
VAR_INPUT set : BIT; END_VAR
VAR_OUTPUT q : BOOL; END_VAR
VAR held : BIT := 1; END_VAR
    IF held = set THEN q := TRUE; ELSE q := FALSE; END_IF;
    held := set;
END_FUNCTION_BLOCK
PROGRAM main
VAR
    flags : Flags;
    latch : Latch;
    ready : BOOL;
    busy : BOOL;
    first : BOOL;
    second : BOOL;
END_VAR
    flags.ready := TRUE;
    flags.busy := flags.ready;
    flags.ready := FALSE;
    flags.count := 7;
    ready := flags.ready = flags.busy;
    busy := flags.busy = flags.busy;
    latch(set := TRUE);
    first := latch.q;
    latch(set := FALSE);
    second := latch.q;
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &CompilerOptions::from_dialect(Dialect::TwinCat));

    assert_eq!(snapshot.read_as::<i32>("ready"), 0);
    assert_eq!(snapshot.read_as::<i32>("busy"), 1);
    assert_eq!(snapshot.read_as::<i32>("first"), 1);
    assert_eq!(snapshot.read_as::<i32>("second"), 0);
}
