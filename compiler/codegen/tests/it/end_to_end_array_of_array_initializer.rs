//! End-to-end tests for an array of arrays whose elements an array
//! initializer gives as array initializers, `[[10, 20, 30], [40, 50, 60]]`.
//!
//! The starting value of each such element is the value a variable of the
//! inner array type with that initializer starts at (see
//! `end_to_end_initial_values.rs` for the requirement); these tests own the
//! positions the initializer can be written in and the shapes it can take.

use crate::common::Snapshot;
use ironplc_parser::options::CompilerOptions;

// The program of the `data/array_2d` test of the IEC 61131-3 conformance
// suite: an array of arrays given its values as nested array initializers.
e2e_i32!(
    end_to_end_when_array_of_arrays_given_array_initializers_then_elements_start_at_them,
    "
TYPE ROW : ARRAY[0..2] OF INT; END_TYPE
PROGRAM main
  VAR_OUTPUT r : INT; END_VAR
  VAR a : ARRAY[0..1] OF ROW := [[10, 20, 30], [40, 50, 60]]; END_VAR
  r := a[1][2];
END_PROGRAM
",
    &[("r", 60)],
);

// A repetition gives each element it covers the same values, `n()` leaves
// `n` elements at the inner array type's default, an element given fewer
// values than it has holds its element type's default in the rest, and an
// element the initializer does not reach starts at the inner array type's
// default.
e2e_i32!(
    end_to_end_when_array_initializers_repeated_and_partial_then_rest_at_defaults,
    "
TYPE ROW : ARRAY[1..2] OF DINT := [8, 9]; END_TYPE
PROGRAM main
  VAR
    a : ARRAY[1..5] OF ROW := [2([1, 2]), 1(), [3]];
    a11 : DINT; a22 : DINT; a31 : DINT; a32 : DINT; a41 : DINT; a42 : DINT;
    a51 : DINT; a52 : DINT;
  END_VAR
  a11 := a[1][1]; a22 := a[2][2];
  a31 := a[3][1]; a32 := a[3][2];
  a41 := a[4][1]; a42 := a[4][2];
  a51 := a[5][1]; a52 := a[5][2];
END_PROGRAM
",
    &[
        ("a11", 1),
        ("a22", 2),
        ("a31", 8),
        ("a32", 9),
        ("a41", 3),
        ("a42", 0),
        ("a51", 8),
        ("a52", 9)
    ],
);

e2e_i32!(
    end_to_end_when_array_type_given_array_initializers_then_variable_starts_at_them,
    "
TYPE
  ROW : ARRAY[1..2] OF DINT;
  GRID : ARRAY[1..2] OF ROW := [[1, 2], [3, 4]];
END_TYPE
PROGRAM main
  VAR g : GRID; r12 : DINT; r21 : DINT; END_VAR
  r12 := g[1][2];
  r21 := g[2][1];
END_PROGRAM
",
    &[("r12", 2), ("r21", 3)],
);

// Three levels: each array initializer lists the elements of its own
// level, and one may list the innermost values of its element flat.
e2e_i32!(
    end_to_end_when_array_initializers_nest_twice_then_innermost_elements_start_at_them,
    "
TYPE
  ROW : ARRAY[1..2] OF DINT;
  GRID : ARRAY[1..2] OF ROW;
END_TYPE
PROGRAM main
  VAR
    cube : ARRAY[1..2] OF GRID := [[[1, 2], [3, 4]], [5, 6, 7]];
    c112 : DINT; c121 : DINT; c211 : DINT; c221 : DINT; c222 : DINT;
  END_VAR
  c112 := cube[1][1][2];
  c121 := cube[1][2][1];
  c211 := cube[2][1][1];
  c221 := cube[2][2][1];
  c222 := cube[2][2][2];
END_PROGRAM
",
    &[
        ("c112", 2),
        ("c121", 3),
        ("c211", 5),
        ("c221", 7),
        ("c222", 0)
    ],
);

e2e_i32!(
    end_to_end_when_array_initializers_hold_structures_then_fields_start_at_them,
    "
TYPE
  S : STRUCT a : DINT; b : DINT := 9; END_STRUCT;
  PAIR : ARRAY[1..2] OF S;
END_TYPE
PROGRAM main
  VAR
    p : ARRAY[1..2] OF PAIR := [[(a := 1), (a := 2, b := 3)], [(b := 4)]];
    a12 : DINT; b12 : DINT; a21 : DINT; b21 : DINT; b22 : DINT;
  END_VAR
  a12 := p[1][2].a; b12 := p[1][2].b;
  a21 := p[2][1].a; b21 := p[2][1].b;
  b22 := p[2][2].b;
END_PROGRAM
",
    &[("a12", 2), ("b12", 3), ("a21", 0), ("b21", 4), ("b22", 9)],
);

#[test]
fn end_to_end_when_structure_field_given_array_initializers_then_elements_start_at_them() {
    let snapshot = Snapshot::run(
        "
TYPE
  ROW : ARRAY[1..2] OF DINT;
  H : STRUCT rows : ARRAY[1..2] OF ROW := [[1, 2], [3, 4]]; END_STRUCT;
END_TYPE
PROGRAM main
  VAR
    d : H;
    h : H := (rows := [1([5]), [6, 7]]);
    d21 : DINT; h11 : DINT; h12 : DINT; h22 : DINT;
  END_VAR
  d21 := d.rows[2][1];
  h11 := h.rows[1][1];
  h12 := h.rows[1][2];
  h22 := h.rows[2][2];
END_PROGRAM
",
        &CompilerOptions::default(),
    );

    assert_eq!(snapshot.read("d21"), 3);
    assert_eq!(snapshot.read("h11"), 5);
    assert_eq!(snapshot.read("h12"), 0);
    assert_eq!(snapshot.read("h22"), 7);
}
