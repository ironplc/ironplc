//! Bounds of arrays and subrange types that name a constant (`--allow-constant-type-params`),
//! by its name alone or through the global variable list (GVL) that
//! declares it.
//! The parser accepts both spellings in any dialect; the analyzer decides
//! whether the constant may be used there.

use super::common::*;

#[test]
fn write_to_string_when_array_bound_names_constant_then_round_trips() {
    let source = "
PROGRAM main
  VAR
    arr : ARRAY[0..cLimit] OF INT;
  END_VAR
END_PROGRAM
";
    assert_round_trips(source, &CompilerOptions::default());
}

#[test]
fn write_to_string_when_array_bound_names_gvl_constant_then_round_trips() {
    let source = "
PROGRAM main
  VAR
    arr : ARRAY[GVL.cFirst..GVL.cLimit, 1..2] OF INT;
  END_VAR
END_PROGRAM
";
    assert_round_trips(source, &CompilerOptions::default());
}

#[test]
fn write_to_string_when_subrange_type_bound_names_gvl_constant_then_round_trips() {
    let source = "
TYPE T : UINT(1..GVL.cLimit); END_TYPE
PROGRAM main
  VAR
    idx : UINT(1..GVL.cLimit);
    arr2 : ARRAY[1..GVL.cLimit - 1] OF UINT(1..GVL.cLimit);
  END_VAR
END_PROGRAM
";
    assert_round_trips(source, &CompilerOptions::default());
}
