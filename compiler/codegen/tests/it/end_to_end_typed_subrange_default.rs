//! End-to-end tests of an integer written with its type as the default of a
//! subrange (`--allow-typed-subrange-default`).

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::Snapshot;

fn flagged() -> CompilerOptions {
    CompilerOptions {
        allow_typed_subrange_default: true,
        ..CompilerOptions::default()
    }
}

#[rstest]
#[case::flag(flagged())]
#[case::rusty(CompilerOptions::from_dialect(Dialect::Rusty))]
#[case::codesys(CompilerOptions::from_dialect(Dialect::Codesys))]
#[case::twincat(CompilerOptions::from_dialect(Dialect::TwinCat))]
fn end_to_end_when_subrange_default_typed_then_variable_starts_at_it(
    #[case] options: CompilerOptions,
) {
    let source = "
TYPE
    Peak : ULINT(18446744073709551614..18446744073709551615) := ULINT#18446744073709551615;
    Cell : STRUCT level : INT(1..5) := INT#4; END_STRUCT;
END_TYPE
PROGRAM main
VAR
    x : Peak;
    m : INT(1..5) := INT#3;
    h : INT(1..20) := INT#16#0F;
    cell : Cell;
    peak : ULINT;
    level : INT;
END_VAR
    peak := x;
    level := cell.level;
END_PROGRAM";
    let snapshot = Snapshot::run(source, &options);
    assert_eq!(u64::MAX, snapshot.read_as::<u64>("peak"));
    assert_eq!(3, snapshot.read_as::<i32>("m"));
    assert_eq!(15, snapshot.read_as::<i32>("h"));
    assert_eq!(4, snapshot.read_as::<i32>("level"));
}
