//! End-to-end integration tests for an array whose element type is a
//! subrange spelled in place (`ARRAY[1..3] OF UINT(1..10)`,
//! `--allow-array-subrange-element`). Each element behaves as a variable
//! declared with that subrange does: without an initializer it starts at
//! the lower bound, and it holds the values of the base type.

use ironplc_parser::options::{CompilerOptions, Dialect};

fn options() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

// Without an initializer, every element starts at its lower bound, in a
// variable, a `TYPE` and a structure field alike.
e2e_i32_with!(
    end_to_end_when_array_subrange_element_no_init_then_elements_are_lower_bound,
    options(),
    "
TYPE
    A : ARRAY[1..2] OF INT(-4..4);
    S : STRUCT
        f : ARRAY[1..2] OF USINT(7..9);
    END_STRUCT;
END_TYPE
PROGRAM main
  VAR
    a : ARRAY[1..3] OF UINT(3..10);
    t : A;
    s : S;
    x : DINT;
    y : DINT;
    z : DINT;
  END_VAR
  x := a[1] + a[3];
  y := t[2];
  z := s.f[2];
END_PROGRAM
",
    &[("x", 6), ("y", -4), ("z", 7)],
);

e2e_i32_with!(
    end_to_end_when_array_subrange_element_with_init_then_elements_take_init,
    options(),
    "
PROGRAM main
  VAR
    a : ARRAY[1..3] OF UINT(1..10) := [2, 2(9)];
    x : UINT;
  END_VAR
  x := a[1] + a[2] + a[3];
END_PROGRAM
",
    &[("x", 20)],
);

e2e_i32_with!(
    end_to_end_when_array_subrange_element_assigned_then_reads_value,
    options(),
    "
PROGRAM main
  VAR
    a : ARRAY[1..3] OF INT(-10..10);
    i : INT;
    x : INT;
  END_VAR
  FOR i := 1 TO 3 DO
    a[i] := -i;
  END_FOR;
  x := a[1] + a[2] + a[3];
END_PROGRAM
",
    &[("x", -6)],
);

// A bound may name a constant, as in TcUnit's
// `ARRAY[1..MaxSuites] OF UINT(1..MaxTests)`.
e2e_i32_with!(
    end_to_end_when_array_subrange_element_constant_bounds_then_lower_bound,
    options(),
    "
VAR_GLOBAL CONSTANT
    MinValue : UINT := 2;
    MaxValue : UINT := 10;
    Count : UINT := 3;
END_VAR
PROGRAM main
  VAR
    a : ARRAY[1..Count] OF UINT(MinValue..MaxValue);
    x : UINT;
  END_VAR
  x := a[1] + a[Count];
END_PROGRAM
",
    &[("x", 4)],
);
