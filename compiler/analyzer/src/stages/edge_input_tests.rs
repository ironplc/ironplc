//! Whole analysis of inputs declared `R_EDGE` or `F_EDGE`: a call names
//! them as it names any other input, a caller reads them back, and an edge
//! input that is not `BOOL` is reported once, as P4110.

use super::tests::analysis_codes;

/// A block with a rising and a falling edge input among its other inputs.
const EDGES: &str = "
FUNCTION_BLOCK Edges
  VAR_INPUT r : BOOL R_EDGE; v : INT; f : BOOL F_EDGE; END_VAR
  VAR_OUTPUT q : BOOL; END_VAR
  q := r AND NOT f;
END_FUNCTION_BLOCK
";

#[test]
fn analyze_when_call_names_edge_inputs_then_ok() {
    let program = format!(
        "{EDGES}
PROGRAM main
  VAR e : Edges; x : BOOL; q : BOOL; raw : BOOL; END_VAR
  e(r := x, v := 1, f := NOT x, q => q);
  e(r := x);
  raw := e.r OR e.f;
END_PROGRAM"
    );
    assert_eq!(analysis_codes(&program), Vec::<String>::new());
}

#[test]
fn analyze_when_program_has_edge_input_then_ok() {
    let program = "
PROGRAM main
  VAR_INPUT x : BOOL R_EDGE; END_VAR
  VAR_OUTPUT q : BOOL; END_VAR
  q := x;
END_PROGRAM";
    assert_eq!(analysis_codes(program), Vec::<String>::new());
}

#[test]
fn analyze_when_call_names_input_not_declared_then_p4002() {
    let program = format!(
        "{EDGES}
PROGRAM main
  VAR e : Edges; END_VAR
  e(nope := TRUE);
END_PROGRAM"
    );
    assert_eq!(analysis_codes(&program), ["P4002"]);
}

#[test]
fn analyze_when_edge_inputs_not_bool_then_only_p4110() {
    let program = "
FUNCTION_BLOCK Wrong
  VAR_INPUT i : INT R_EDGE; s : STRING F_EDGE; t : TON R_EDGE; END_VAR
  VAR_OUTPUT q : BOOL; END_VAR
  q := i > 0;
END_FUNCTION_BLOCK
PROGRAM main
  VAR w : Wrong; END_VAR
  w(i := 1, s := 'a');
END_PROGRAM";
    assert_eq!(analysis_codes(program), ["P4110", "P4110", "P4110"]);
}
