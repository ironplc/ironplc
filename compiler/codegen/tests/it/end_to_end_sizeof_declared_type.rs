//! End-to-end tests of `SIZEOF` of the name of a type the program declares,
//! enabled by `--allow-sizeof`: in a statement, in an array bound, with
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
fn end_to_end_when_sizeof_of_structure_then_bound_constant_and_statement_take_its_size(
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

FUNCTION is_record : BOOL
VAR_INPUT cbLen : UDINT; END_VAR
    is_record := cbLen = SIZEOF(ST_Rec);
END_FUNCTION

PROGRAM main
VAR CONSTANT
    PER_RECORD : USINT := 4;
    RECORD_SIZE : UDINT := SIZEOF(ST_Rec);
END_VAR
VAR
    buf : ARRAY[0..(2 * (SIZEOF(ST_Rec) + PER_RECORD)) - 1] OF BYTE;
    size : UDINT;
    direct : UDINT;
    passed : BOOL;
    last : BYTE;
END_VAR
    size := RECORD_SIZE;
    direct := SIZEOF(ST_Rec);
    passed := is_record(cbLen := SIZEOF(ST_Rec));
    (* 2 * (516 + 4) bytes: indices 0 to 1039. *)
    buf[1039] := 42;
    last := buf[1039];
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options);

    assert_eq!(516, snapshot.read_as::<u32>("size"));
    assert_eq!(516, snapshot.read_as::<u32>("direct"));
    assert_eq!(1, snapshot.read_as::<u8>("passed"));
    assert_eq!(42, snapshot.read_as::<u8>("last"));
}

/// The name of a type that is not a structure has the size that a variable
/// of the type has, in a constant and in a statement.
#[rstest]
#[case::string_without_length("STRING", 81)]
#[case::wide_string_without_length("WSTRING", 162)]
#[case::array_of_strings("ARRAY[0..2, 1..2] OF STRING[4]", 30)]
#[case::enumeration("(A, B)", 2)]
#[case::enumeration_with_base("(A, B) LWORD", 8)]
#[case::subrange("UINT(1..10)", 2)]
#[case::alias("LTIME", 8)]
#[case::padded_structure("STRUCT a : INT; b : DINT; END_STRUCT", 8)]
#[case::structure_padded_at_the_end("STRUCT a : LREAL; b : BYTE; END_STRUCT", 16)]
fn end_to_end_when_sizeof_of_type_then_size_of_a_variable(
    #[case] specification: &str,
    #[case] size: i32,
) {
    let source = format!(
        "TYPE T : {specification}; END_TYPE
         PROGRAM main
           VAR CONSTANT K : DINT := SIZEOF(T); END_VAR
           VAR v : T; of_constant : DINT; of_type : DINT; of_variable : DINT; END_VAR
           of_constant := K;
           of_type := SIZEOF(T);
           of_variable := SIZEOF(v);
         END_PROGRAM"
    );
    assert_run_with::<i32>(
        &source,
        &CompilerOptions::from_profile(Profile::TwinCat),
        &[
            ("of_constant", size),
            ("of_type", size),
            ("of_variable", size),
        ],
    );
}

/// The attribute reaches a variable of the structure, and what it holds is
/// not affected.
#[test]
fn end_to_end_when_structure_has_pack_mode_then_size_without_padding() {
    let source = "
{attribute 'pack_mode' := '1'}
TYPE Packed : STRUCT a : BYTE; b : DINT; END_STRUCT; END_TYPE
PROGRAM main
VAR
    p : Packed;
    list : ARRAY[1..3] OF Packed;
    of_type : DINT;
    of_variable : DINT;
    of_array : DINT;
    held : DINT;
END_VAR
    p.a := 1;
    p.b := 70000;
    list[2] := p;
    of_type := SIZEOF(Packed);
    of_variable := SIZEOF(p);
    of_array := SIZEOF(list);
    held := list[2].b;
END_PROGRAM
";
    assert_run_with::<i32>(
        source,
        &CompilerOptions::from_profile(Profile::TwinCat),
        &[
            ("of_type", 5),
            ("of_variable", 5),
            ("of_array", 15),
            ("held", 70000),
        ],
    );
}
