//! Pointers and references declared directly as global variables
//! (`VAR_GLOBAL`) and as external declarations of them (`VAR_EXTERNAL`).

use super::common::*;

#[test]
fn write_to_string_when_global_pointer_and_references_then_round_trips() {
    let source = "
CONFIGURATION config
  VAR_GLOBAL
    x : INT;
    p : POINTER TO INT := REF(x);
    q : POINTER TO POINTER TO INT;
    r : REFERENCE TO INT;
    s : REF_TO INT := NULL;
  END_VAR
  RESOURCE resource1 ON PLC
    PROGRAM plc_task_instance : plc_prg;
  END_RESOURCE
END_CONFIGURATION

PROGRAM plc_prg
  VAR_EXTERNAL
    p : POINTER TO INT;
    r : REFERENCE TO INT;
    s : REF_TO INT;
  END_VAR
  p^ := 1;
END_PROGRAM
";
    assert_round_trips(source, &CompilerOptions::from_dialect(Dialect::Codesys));
}
