//! End-to-end tests for a whole array of structures assigned to the one a
//! reference refers to: `p^ := z` through a `REF_TO`, and `a := z` to a
//! `VAR_IN_OUT` parameter (REQ-LOW-codegen-193).
//!
//! The copy sizes its destination by the descriptor the reference's
//! declaration registers, and its source by the array variable's, and the VM
//! refuses a copy whose two sizes differ (V9018). An array of structures
//! takes the slots of all its structures' fields, so a destination described
//! as one slot for each structure stopped the program. Each test here would
//! have stopped that way.
//!
//! The tests read back through the array the reference refers to, never
//! through the reference: this backend compiles no read of an element
//! through a reference to an array of structures yet.

use crate::common::Snapshot;
use ironplc_parser::options::{CompilerOptions, Dialect};

// Every field of every element arrives: the first and last elements witness
// the ends of the region, and both fields of each that the whole structure
// is copied, not only its first slot.
e2e_i32_with!(
    end_to_end_when_array_of_structures_copied_through_ref_to_then_every_field_arrives,
    CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
    "
TYPE Q : STRUCT x : DINT; y : INT; END_STRUCT; AQ : ARRAY[0..2] OF Q; END_TYPE

PROGRAM main
  VAR
    aq : AQ;
    aq2 : AQ;
    paq : REF_TO AQ;
    x0 : DINT;
    y0 : INT;
    x1 : DINT;
    y1 : INT;
    x2 : DINT;
    y2 : INT;
  END_VAR
  aq2[0].x := 10;
  aq2[0].y := 11;
  aq2[1].x := 20;
  aq2[1].y := 21;
  aq2[2].x := 30;
  aq2[2].y := 31;
  paq := REF(aq);
  paq^ := aq2;
  x0 := aq[0].x;
  y0 := aq[0].y;
  x1 := aq[1].x;
  y1 := aq[1].y;
  x2 := aq[2].x;
  y2 := aq[2].y;
END_PROGRAM
",
    &[
        ("x0", 10),
        ("y0", 11),
        ("x1", 20),
        ("y1", 21),
        ("x2", 30),
        ("y2", 31)
    ],
);

// The referenced array has storage of its own (REQ-LOW-codegen-165): a store
// to the source after the copy leaves it as it is, and a store to it leaves
// the source as it is.
e2e_i32_with!(
    end_to_end_when_array_of_structures_copied_through_ref_to_then_source_is_not_aliased,
    CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
    "
TYPE Q : STRUCT x : DINT; y : INT; END_STRUCT; AQ : ARRAY[0..2] OF Q; END_TYPE

PROGRAM main
  VAR
    aq : AQ;
    aq2 : AQ;
    paq : REF_TO AQ;
    dst_x : DINT;
    dst_y : INT;
    src_x : DINT;
    src_y : INT;
  END_VAR
  aq2[2].x := 5;
  aq2[2].y := 6;
  paq := REF(aq);
  paq^ := aq2;
  aq2[2].x := 50;
  aq[2].y := 60;
  dst_x := aq[2].x;
  dst_y := aq[2].y;
  src_x := aq2[2].x;
  src_y := aq2[2].y;
END_PROGRAM
",
    &[("dst_x", 5), ("dst_y", 60), ("src_x", 50), ("src_y", 6)],
);

// The elements of every dimension are counted: the last element of the last
// row is the far end of the region.
e2e_i32_with!(
    end_to_end_when_two_dimensional_array_of_structures_copied_through_ref_to_then_last_element_arrives,
    CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
    "
TYPE Q : STRUCT x : DINT; y : INT; END_STRUCT; AQ : ARRAY[0..1, 0..2] OF Q; END_TYPE

PROGRAM main
  VAR
    aq : AQ;
    aq2 : AQ;
    paq : REF_TO AQ;
    first_x : DINT;
    last_y : INT;
  END_VAR
  aq2[0, 0].x := 7;
  aq2[1, 2].y := 8;
  paq := REF(aq);
  paq^ := aq2;
  first_x := aq[0, 0].x;
  last_y := aq[1, 2].y;
END_PROGRAM
",
    &[("first_x", 7), ("last_y", 8)],
);

// A `VAR_IN_OUT` array of structures is reached through a reference too, in
// standard IEC 61131-3 with no dialect: a whole array assigned to it is
// copied into the caller's array.
e2e_i32!(
    end_to_end_when_array_of_structures_assigned_to_var_in_out_then_callers_array_holds_copy,
    "
TYPE Q : STRUCT x : DINT; y : INT; END_STRUCT; AQ : ARRAY[0..2] OF Q; END_TYPE

FUNCTION_BLOCK FILL
  VAR_IN_OUT
    a : AQ;
  END_VAR
  VAR
    local : AQ;
  END_VAR
  local[0].x := 3;
  local[2].y := 4;
  a := local;
END_FUNCTION_BLOCK

PROGRAM main
  VAR
    aq : AQ;
    f : FILL;
    x0 : DINT;
    y2 : INT;
  END_VAR
  f(a := aq);
  x0 := aq[0].x;
  y2 := aq[2].y;
END_PROGRAM
",
    &[("x0", 3), ("y2", 4)],
);

/// A structure with a STRING field takes the slots of the string too, and
/// the copy carries its characters: the fields on either side of the string
/// witness that the elements stay in step, and a store to the source's
/// string after the copy leaves the copy as it is.
#[test]
fn end_to_end_when_array_of_structures_with_string_copied_through_ref_to_then_strings_arrive() {
    let snapshot = Snapshot::run(
        "
TYPE Q : STRUCT x : DINT; s : STRING[5]; y : INT; END_STRUCT; AQ : ARRAY[0..2] OF Q; END_TYPE

PROGRAM main
  VAR
    aq : AQ;
    aq2 : AQ;
    paq : REF_TO AQ;
    s0 : STRING[5];
    s2 : STRING[5];
    x2 : DINT;
    y2 : INT;
  END_VAR
  aq2[0].s := 'ab';
  aq2[2].x := 1;
  aq2[2].s := 'cdefg';
  aq2[2].y := 2;
  paq := REF(aq);
  paq^ := aq2;
  aq2[2].s := 'zz';
  s0 := aq[0].s;
  s2 := aq[2].s;
  x2 := aq[2].x;
  y2 := aq[2].y;
END_PROGRAM
",
        &CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
    );
    assert_eq!(snapshot.read("s0"), "ab");
    assert_eq!(snapshot.read("s2"), "cdefg");
    assert_eq!(snapshot.read_as::<i32>("x2"), 1);
    assert_eq!(snapshot.read_as::<i32>("y2"), 2);
}
