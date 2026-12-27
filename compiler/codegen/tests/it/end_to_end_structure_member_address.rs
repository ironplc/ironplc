//! End-to-end tests of an incomplete address on an element of a structure
//! (`--allow-structure-member-address`): the element is an ordinary one, as
//! a variable with an incomplete address is an ordinary variable.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::assert_run_with;

#[rstest]
#[case::flag(CompilerOptions {
    allow_structure_member_address: true,
    ..CompilerOptions::default()
})]
#[case::rusty(CompilerOptions::from_dialect(Dialect::Rusty))]
#[case::twincat(CompilerOptions::from_dialect(Dialect::TwinCat))]
fn end_to_end_when_structure_element_has_address_then_ordinary_element(
    #[case] options: CompilerOptions,
) {
    let source = "
TYPE
    Io : STRUCT
        start AT %I* : BOOL;
        speed AT %Q* : INT := 5;
        count : INT := 7;
    END_STRUCT;
END_TYPE
PROGRAM main
VAR
    a, b : Io;
    before, speed, other, count : INT;
    start : BOOL;
END_VAR
    before := a.speed;
    a.speed := 9;
    speed := a.speed;
    other := b.speed;
    count := a.count;
    start := a.start;
END_PROGRAM";
    assert_run_with::<i32>(
        source,
        &options,
        &[
            ("before", 5),
            ("speed", 9),
            ("other", 5),
            ("count", 7),
            ("start", 0),
        ],
    );
}
