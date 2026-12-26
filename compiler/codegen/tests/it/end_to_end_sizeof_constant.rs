//! End-to-end tests of `SIZEOF` of a type's name as a constant: in an
//! array bound, enabled by `--allow-sizeof` with
//! `--allow-constant-type-params`, and in a `VAR CONSTANT` initializer,
//! with `--allow-constant-initializer-expressions`; and by the dialects
//! that include them.

use ironplc_parser::options::{CompilerOptions, Dialect, Profile};
use rstest::rstest;

use crate::common::{assert_run_with, Snapshot};

fn flagged() -> CompilerOptions {
    CompilerOptions {
        allow_sizeof: true,
        allow_constant_type_params: true,
        allow_constant_initializer_expressions: true,
        ..CompilerOptions::default()
    }
}

#[rstest]
#[case::flag(flagged())]
#[case::twincat(CompilerOptions::from_dialect(Dialect::TwinCat))]
fn end_to_end_when_sizeof_of_structure_is_constant_then_buffer_and_constant_take_its_size(
    #[case] options: CompilerOptions,
) {
    // The TcUnit shape: a byte buffer sized from a record's size.
    let source = "
TYPE ST_Rec :
STRUCT
    mask : DWORD;
    text : STRING[255];
    arg : STRING[255];
END_STRUCT;
END_TYPE

PROGRAM main
VAR CONSTANT
    PER_RECORD : USINT := 4;
    RECORD_SIZE : UDINT := SIZEOF(ST_Rec);
END_VAR
VAR
    buf : ARRAY[0..(2 * (SIZEOF(ST_Rec) + PER_RECORD)) - 1] OF BYTE;
    size : UDINT;
    last : BYTE;
END_VAR
    size := RECORD_SIZE;
    (* 2 * (516 + 4) bytes: indices 0 to 1039. *)
    buf[1039] := 42;
    last := buf[1039];
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options);

    assert_eq!(516, snapshot.read_as::<u32>("size"));
    assert_eq!(42, snapshot.read_as::<u8>("last"));
}

/// A string type without a length has the size as a constant that a
/// variable of it has when the program runs.
#[rstest]
#[case::string("STRING", 81)]
#[case::wide_string("WSTRING", 162)]
fn end_to_end_when_sizeof_of_string_without_length_is_constant_then_size_of_a_variable(
    #[case] string: &str,
    #[case] size: i32,
) {
    let source = format!(
        "TYPE Text : {string}; END_TYPE
         PROGRAM main
           VAR CONSTANT K : DINT := SIZEOF(Text); END_VAR
           VAR v : Text; of_constant : DINT; of_variable : DINT; END_VAR
           of_constant := K;
           of_variable := SIZEOF(v);
         END_PROGRAM"
    );
    assert_run_with::<i32>(
        &source,
        &CompilerOptions::from_profile(Profile::TwinCat),
        &[("of_constant", size), ("of_variable", size)],
    );
}
