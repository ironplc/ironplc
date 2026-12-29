//! A method a function block inherits through `EXTENDS` reaches whatever a
//! field of the block that declares it holds, on the derived instance: an
//! array, a structure, a string or an instance (REQ-LOW-codegen-222).
//!
//! A call from a body of the derived block runs the block's copy of the
//! method, and a call from the program runs the method itself on the fields
//! the instance inherits (REQ-LOW-codegen-178). Every test calls the method
//! both ways on one instance and has the method change the field it
//! returns, so the second call tells whether the first one wrote the
//! instance's own field.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::assert_run_with;

/// What the base block's fields hold: an array, a structure, and an
/// instance with an input, an output and a string output.
const TYPES: &str = "
TYPE
  PAIR : ARRAY[0..1] OF INT;
  POINT : STRUCT a : INT; b : INT := 7; END_STRUCT;
END_TYPE

FUNCTION_BLOCK Inner
  VAR_INPUT x : INT; END_VAR
  VAR_OUTPUT y : INT; t : STRING; END_VAR
  y := x + 1;
  t := CONCAT(t, 'a');
END_FUNCTION_BLOCK
";

/// A block that inherits `M` from the block it extends, whose body calls it.
const ONE_LEVEL: &str = "
FUNCTION_BLOCK Top EXTENDS Base
  VAR_OUTPUT o : INT; END_VAR
  o := M();
END_FUNCTION_BLOCK
";

/// A block that inherits `M` from the block that the block it extends
/// extends, whose body calls it. Each block declares fields of its own, so
/// the inherited fields are the first of several.
const TWO_LEVELS: &str = "
FUNCTION_BLOCK Middle EXTENDS Base
  VAR mid : PAIR; END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK Top EXTENDS Middle
  VAR_OUTPUT o : INT; END_VAR
  VAR own : POINT; END_VAR
  o := M();
END_FUNCTION_BLOCK
";

/// A program that calls the method `M` of `Base`, which declares `fields`
/// and runs `body`, on an instance of the block `derived` declares, `Top`:
/// first from that block's body, then from the program.
fn calls_inherited(derived: &str, fields: &str, body: &str) -> String {
    format!(
        "{TYPES}
FUNCTION_BLOCK Base
  VAR {fields} END_VAR
  METHOD M : INT
    {body}
  END_METHOD
END_FUNCTION_BLOCK
{derived}
PROGRAM main
  VAR d : Top; from_body : INT; from_program : INT; END_VAR
  d();
  from_body := d.o;
  from_program := d.M();
END_PROGRAM
"
    )
}

fn codesys() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::Codesys)
}

// Each case is a kind of field the layout keeps apart from a plain value,
// with the slot its body reaches it through: before the copy named the
// derived block's, the call from the body stopped with V9005.
#[rstest]
#[case::array_element("vals : PAIR := [3, 5];", "vals[1] := vals[1] + 1; M := vals[1];", 6)]
#[case::array_element_at_variable(
    "vals : PAIR := [3, 5]; k : INT := 1;",
    "vals[k] := vals[k] + 1; M := vals[k];",
    6
)]
#[case::whole_array(
    "vals : PAIR := [3, 5]; kept : PAIR;",
    "kept := vals; vals[1] := vals[1] + 1; M := kept[0] + kept[1];",
    8
)]
#[case::structure_field("st : POINT;", "st.b := st.b + 1; M := st.b;", 8)]
#[case::whole_structure(
    "st : POINT; kept : POINT;",
    "kept := st; st.b := st.b + 1; M := kept.a + kept.b;",
    7
)]
#[case::array_of_structures(
    "sts : ARRAY[0..1] OF POINT;",
    "sts[1].b := sts[1].b + 1; M := sts[1].b;",
    8
)]
#[case::string("s : STRING := 'ab';", "s := CONCAT(s, 'c'); M := LEN(s);", 3)]
#[case::instance("i : Inner;", "i(x := i.y); M := i.y;", 1)]
#[case::string_of_instance("i : Inner;", "i(); M := LEN(i.t);", 1)]
#[case::array_of_instances(
    "ia : ARRAY[0..1] OF Inner;",
    "ia[1].x := ia[1].x + 1; M := ia[1].x;",
    1
)]
#[case::standard_block("c : CTU;", "c(CU := FALSE); c(CU := TRUE, PV := 9); M := c.CV;", 1)]
#[case::reference_to_array(
    "vals : PAIR := [3, 5]; r : REF_TO PAIR;",
    "r := REF(vals); r^[1] := r^[1] + 1; M := vals[1];",
    6
)]
fn end_to_end_when_inherited_method_reaches_field_of_base_then_runs_on_derived_instance(
    #[values(ONE_LEVEL, TWO_LEVELS)] derived: &str,
    #[case] fields: &str,
    #[case] body: &str,
    #[case] first: i32,
) {
    assert_run_with(
        &calls_inherited(derived, fields, body),
        &codesys(),
        &[("from_body", first), ("from_program", first + 1)],
    );
}

// A method a block in the middle of the chain declares names the fields of
// the block it extends as its own block's.
#[test]
fn end_to_end_when_method_of_middle_block_reaches_fields_of_both_then_runs_on_derived_instance() {
    let source = format!(
        "{TYPES}
FUNCTION_BLOCK Base
  VAR vals : PAIR := [3, 5]; st : POINT; END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK Middle EXTENDS Base
  VAR mid : PAIR := [100, 200]; END_VAR
  METHOD M : INT
    mid[1] := mid[1] + vals[0];
    st.b := st.b + 1;
    M := mid[1] + st.b;
  END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK Top EXTENDS Middle
  VAR_OUTPUT o : INT; END_VAR
  o := M();
END_FUNCTION_BLOCK

PROGRAM main
  VAR d : Top; from_body : INT; from_program : INT; END_VAR
  d();
  from_body := d.o;
  from_program := d.M();
END_PROGRAM
"
    );
    assert_run_with(
        &source,
        &codesys(),
        &[("from_body", 211), ("from_program", 215)],
    );
}

// A copy that calls the block's copy of another inherited method: each
// reaches the fields in the derived block's slots.
#[test]
fn end_to_end_when_inherited_method_calls_inherited_sibling_on_array_then_both_reach_it() {
    let source = format!(
        "{TYPES}
FUNCTION_BLOCK Base
  VAR vals : PAIR := [3, 5]; st : POINT; END_VAR
  METHOD Bump : INT
    vals[1] := vals[1] + 1;
    Bump := vals[1];
  END_METHOD
  METHOD M : INT
    st.b := Bump() + Bump();
    M := st.b + vals[1];
  END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK Top EXTENDS Base
  VAR_OUTPUT o : INT; END_VAR
  o := M();
END_FUNCTION_BLOCK

PROGRAM main
  VAR d : Top; from_body : INT; from_program : INT; END_VAR
  d();
  from_body := d.o;
  from_program := d.M();
END_PROGRAM
"
    );
    assert_run_with(
        &source,
        &codesys(),
        &[("from_body", 20), ("from_program", 26)],
    );
}
