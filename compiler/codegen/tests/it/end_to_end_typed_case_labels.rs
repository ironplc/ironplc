//! End-to-end tests of an integer written with its type as a `CASE` label or
//! a bound of one (`--allow-typed-case-labels`).

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::assert_run_with;

fn flagged() -> CompilerOptions {
    CompilerOptions {
        allow_typed_case_labels: true,
        ..CompilerOptions::default()
    }
}

#[rstest]
#[case::flag(flagged())]
#[case::rusty(CompilerOptions::from_dialect(Dialect::Rusty))]
#[case::codesys(CompilerOptions::from_dialect(Dialect::Codesys))]
#[case::twincat(CompilerOptions::from_dialect(Dialect::TwinCat))]
fn end_to_end_when_case_labels_typed_then_selects_by_value(#[case] options: CompilerOptions) {
    let source = "
PROGRAM main
VAR
    n : INT := -5;
    hi : ULINT := ULINT#16#FFFF_FFFF_FFFF_FFFF;
    a, b, c, d, i : INT;
END_VAR
    CASE n OF
        INT#5: a := 1;
        INT#-5: a := 2;
    END_CASE;
    CASE hi OF
        ULINT#18446744073709551614: b := 1;
        ULINT#18446744073709551615: b := 2;
    END_CASE;
    n := 5;
    CASE n OF
        4: c := 1;
        WORD#16#5: c := 2;
    END_CASE;
    FOR i := 1 TO 10 DO
        CASE i OF
            INT#3..INT#6: d := d + 1;
        END_CASE;
    END_FOR;
END_PROGRAM";
    assert_run_with::<i32>(source, &options, &[("a", 2), ("b", 2), ("c", 2), ("d", 4)]);
}
