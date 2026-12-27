//! End-to-end tests for `SIZEOF` of an elementary type's name.

use crate::common::assert_run_with;
use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

/// The size of each type is the one TwinCAT documents, and the same as
/// `SIZEOF` of a variable of the type gives. It is the same where it is a
/// constant: in a `VAR CONSTANT` initializer and in an array bound.
#[rstest]
#[case::bool("BOOL", 1)]
#[case::byte("BYTE", 1)]
#[case::word("WORD", 2)]
#[case::dword("DWORD", 4)]
#[case::lword("LWORD", 8)]
#[case::sint("SINT", 1)]
#[case::usint("USINT", 1)]
#[case::int("INT", 2)]
#[case::uint("UINT", 2)]
#[case::dint("DINT", 4)]
#[case::udint("UDINT", 4)]
#[case::lint("LINT", 8)]
#[case::ulint("ULINT", 8)]
#[case::real("REAL", 4)]
#[case::lreal("LREAL", 8)]
#[case::time("TIME", 4)]
#[case::ltime("LTIME", 8)]
#[case::date("DATE", 4)]
#[case::ldate("LDATE", 8)]
#[case::time_of_day("TIME_OF_DAY", 4)]
#[case::ltime_of_day("LTIME_OF_DAY", 8)]
#[case::date_and_time("DATE_AND_TIME", 4)]
#[case::ldate_and_time("LDATE_AND_TIME", 8)]
fn run_when_sizeof_type_name_then_size_of_a_variable_of_the_type(
    #[case] type_name: &str,
    #[case] size: i32,
) {
    let source = format!(
        "PROGRAM main
           VAR CONSTANT K : DINT := SIZEOF({type_name}); END_VAR
           VAR
             v : {type_name};
             bytes : ARRAY[1..SIZEOF({type_name})] OF BYTE;
             of_type : DINT;
             of_variable : DINT;
             of_constant : DINT;
             of_bound : DINT;
           END_VAR
           of_type := SIZEOF({type_name});
           of_variable := SIZEOF(v);
           of_constant := K;
           of_bound := SIZEOF(bytes);
         END_PROGRAM"
    );
    assert_run_with::<i32>(
        &source,
        &CompilerOptions::from_dialect(Dialect::TwinCat),
        &[
            ("of_type", size),
            ("of_variable", size),
            ("of_constant", size),
            ("of_bound", size),
        ],
    );
}
