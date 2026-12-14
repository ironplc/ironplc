//! End-to-end tests for an array of structures whose elements an array
//! initializer gives as structure initializers, `[(a := 1), (a := 2)]`.
//!
//! The starting value of each such element is the structure's default with
//! the fields it names applied over it (see `end_to_end_initial_values.rs`
//! for the requirement); these tests own the positions the initializer can be
//! written in and the shapes it can take.

use crate::common::Snapshot;
use ironplc_parser::options::CompilerOptions;

e2e_i32!(
    end_to_end_when_array_variable_given_structures_then_elements_start_at_them,
    "
TYPE S : STRUCT a : DINT; END_STRUCT; END_TYPE
PROGRAM main
  VAR x : ARRAY[1..2] OF S := [(a := 1), (a := 2)]; r1 : DINT; r2 : DINT; END_VAR
  r1 := x[1].a;
  r2 := x[2].a;
END_PROGRAM
",
    &[("r1", 1), ("r2", 2)],
);

e2e_i32!(
    end_to_end_when_array_type_given_structures_then_variable_starts_at_them,
    "
TYPE
  S : STRUCT a : DINT; END_STRUCT;
  A : ARRAY[1..2] OF S := [(a := 1), (a := 2)];
END_TYPE
PROGRAM main
  VAR x : A; r1 : DINT; r2 : DINT; END_VAR
  r1 := x[1].a;
  r2 := x[2].a;
END_PROGRAM
",
    &[("r1", 1), ("r2", 2)],
);

// A repetition gives each element it covers the same fields, a field an
// element leaves out keeps the structure's default, and an element the
// initializer does not reach starts at the default.
e2e_i32!(
    end_to_end_when_structure_repeated_and_partial_then_rest_at_structure_default,
    "
TYPE S : STRUCT a : DINT; b : DINT := 9; END_STRUCT; END_TYPE
PROGRAM main
  VAR
    x : ARRAY[1..4] OF S := [2((a := 5)), (b := 3)];
    a1 : DINT; b1 : DINT; a2 : DINT; a3 : DINT; b3 : DINT; a4 : DINT; b4 : DINT;
  END_VAR
  a1 := x[1].a; b1 := x[1].b; a2 := x[2].a;
  a3 := x[3].a; b3 := x[3].b;
  a4 := x[4].a; b4 := x[4].b;
END_PROGRAM
",
    &[
        ("a1", 5),
        ("b1", 9),
        ("a2", 5),
        ("a3", 0),
        ("b3", 3),
        ("a4", 0),
        ("b4", 9)
    ],
);

e2e_i32!(
    end_to_end_when_structure_value_has_nested_structure_and_array_then_reads_back,
    "
TYPE
  P : STRUCT x : DINT; y : DINT; END_STRUCT;
  S : STRUCT p : P; v : ARRAY[1..2] OF DINT; END_STRUCT;
END_TYPE
PROGRAM main
  VAR
    x : ARRAY[1..2] OF S := [(p := (x := 2, y := 3), v := [4, 5]), (p := (y := 6))];
    y1 : DINT; v2 : DINT; x2 : DINT; y2 : DINT;
  END_VAR
  y1 := x[1].p.y; v2 := x[1].v[2]; x2 := x[2].p.x; y2 := x[2].p.y;
END_PROGRAM
",
    &[("y1", 3), ("v2", 5), ("x2", 0), ("y2", 6)],
);

// A structure field's default and a structure initializer's member are
// array initializers too.
e2e_i32!(
    end_to_end_when_array_field_given_structures_then_reads_back,
    "
TYPE
  S : STRUCT a : DINT; END_STRUCT;
  H : STRUCT items : ARRAY[1..2] OF S := [(a := 1), (a := 2)]; END_STRUCT;
END_TYPE
PROGRAM main
  VAR h : H; g : H := (items := [(a := 3), (a := 4)]); r1 : DINT; r2 : DINT; END_VAR
  r1 := h.items[2].a;
  r2 := g.items[2].a;
END_PROGRAM
",
    &[("r1", 2), ("r2", 4)],
);

e2e_i32!(
    end_to_end_when_multidimensional_array_given_structures_then_row_by_row,
    "
TYPE S : STRUCT a : DINT; END_STRUCT; END_TYPE
PROGRAM main
  VAR x : ARRAY[1..2, 1..2] OF S := [(a := 1), (a := 2), (a := 3), (a := 4)]; r : DINT; END_VAR
  r := x[2, 1].a;
END_PROGRAM
",
    &[("r", 3)],
);

e2e_i32!(
    end_to_end_when_global_array_given_structures_then_reads_back,
    "
TYPE S : STRUCT a : DINT; END_STRUCT; END_TYPE
CONFIGURATION config
  RESOURCE res ON PLC
    VAR_GLOBAL g : ARRAY[1..2] OF S := [(a := 7), (a := 8)]; END_VAR
    TASK t(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM p WITH t : main;
  END_RESOURCE
END_CONFIGURATION
PROGRAM main
  VAR_EXTERNAL g : ARRAY[1..2] OF S; END_VAR
  VAR r : DINT; END_VAR
  r := g[2].a;
END_PROGRAM
",
    &[("r", 8)],
);

// A function's local starts again at its initializer on every call.
e2e_i32!(
    end_to_end_when_function_local_given_structures_then_reset_on_every_call,
    "
TYPE S : STRUCT a : DINT; END_STRUCT; END_TYPE
FUNCTION f : DINT
  VAR x : ARRAY[1..2] OF S := [(a := 1), (a := 2)]; END_VAR
  f := x[2].a;
  x[2].a := 100;
END_FUNCTION
PROGRAM main
  VAR r1 : DINT; r2 : DINT; END_VAR
  r1 := f();
  r2 := f();
END_PROGRAM
",
    &[("r1", 2), ("r2", 2)],
);

e2e_i32!(
    end_to_end_when_structure_value_names_enumerated_values_then_reads_back,
    "
TYPE
  C : (RED, GREEN, BLUE);
  S : STRUCT c : C; END_STRUCT;
END_TYPE
PROGRAM main
  VAR x : ARRAY[1..2] OF S := [(c := GREEN), (c := C#BLUE)]; ok : BOOL; END_VAR
  ok := x[1].c = GREEN AND x[2].c = BLUE;
END_PROGRAM
",
    &[("ok", 1)],
);

#[test]
fn end_to_end_when_structure_value_has_string_field_then_reads_back() {
    let snapshot = Snapshot::run(
        "
TYPE S : STRUCT n : STRING[10]; a : DINT; END_STRUCT; END_TYPE
PROGRAM main
  VAR
    x : ARRAY[1..2] OF S := [(n := 'ab', a := 1), (a := 2)];
    first : STRING[10]; second : STRING[10];
  END_VAR
  first := x[1].n;
  second := x[2].n;
END_PROGRAM
",
        &CompilerOptions::default(),
    );

    assert_eq!(snapshot.read("first"), "ab");
    assert_eq!(snapshot.read("second"), "");
}
