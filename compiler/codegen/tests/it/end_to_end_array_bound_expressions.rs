//! End-to-end tests of an array whose bounds are constant expressions
//! (`ARRAY[0..SIZE - 1]`), enabled by `--allow-constant-type-params` and by
//! the dialects that include it.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::Snapshot;

fn flagged() -> CompilerOptions {
    CompilerOptions {
        allow_top_level_var_global: true,
        allow_constant_type_params: true,
        ..CompilerOptions::default()
    }
}

#[rstest]
#[case::flag(flagged())]
#[case::twincat(CompilerOptions::from_dialect(Dialect::TwinCat))]
fn end_to_end_when_upper_bound_is_local_constant_minus_one_then_every_element_holds_a_value(
    #[case] options: CompilerOptions,
) {
    // The corpus shape: a local constant size, the array indexed from zero.
    let source = "
PROGRAM main
VAR CONSTANT
    SIZE : UINT := 4;
END_VAR
VAR
    queue : ARRAY[0..SIZE - 1] OF DINT;
    i : UINT;
    sum : DINT;
    last : DINT;
END_VAR
    FOR i := 0 TO SIZE - 1 DO
        queue[i] := UINT_TO_DINT(i) * 10;
    END_FOR;
    FOR i := 0 TO SIZE - 1 DO
        sum := sum + queue[i];
    END_FOR;
    last := queue[SIZE - 1];
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options);

    assert_eq!(60, snapshot.read_as::<i32>("sum"));
    assert_eq!(30, snapshot.read_as::<i32>("last"));
}

#[rstest]
#[case::flag(flagged())]
#[case::twincat(CompilerOptions::from_dialect(Dialect::TwinCat))]
fn end_to_end_when_bounds_are_expressions_over_global_constant_then_elements_are_distinct(
    #[case] options: CompilerOptions,
) {
    let source = "
VAR_GLOBAL CONSTANT
    N : INT := 2;
END_VAR

PROGRAM main
VAR
    a : ARRAY[-N..(N * 2) + 1, 1..N] OF DINT;
    low : DINT;
    high : DINT;
END_VAR
    a[-2, 1] := 7;
    a[5, 2] := 9;
    low := a[-N, 1];
    high := a[N * 2 + 1, N];
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options);

    assert_eq!(7, snapshot.read_as::<i32>("low"));
    assert_eq!(9, snapshot.read_as::<i32>("high"));
}
