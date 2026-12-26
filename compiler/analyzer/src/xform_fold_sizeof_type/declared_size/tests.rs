use super::*;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_parser::parse_program;
use rstest::rstest;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_profile(Profile::TwinCat)
}

/// The size of the type `T` that `types` declares, under the twincat
/// profile. `N` is a constant of 9.
fn size_of_t(types: &str) -> Result<i128, Unsized> {
    size_of_t_with(types, &twincat())
}

/// The size of the type `T` that `types` declares, under `options`.
fn size_of_t_with(types: &str, options: &CompilerOptions) -> Result<i128, Unsized> {
    let source = format!("VAR_GLOBAL CONSTANT N : INT := 9; END_VAR {types}");
    let options = CompilerOptions {
        allow_top_level_var_global: true,
        ..*options
    };
    let lib = parse_program(&source, &FileId::default(), &options).unwrap();
    DeclaredSizes::of(&lib, &options).size_of(&TypeName::from("T"))
}

#[rstest]
#[case::alias_of_elementary("TYPE T : DINT; END_TYPE", 4)]
#[case::alias_of_time("TYPE T : TIME; END_TYPE", 4)]
#[case::alias_of_long_date_and_time("TYPE T : LDT; END_TYPE", 8)]
#[case::string_type("TYPE T : STRING(255); END_TYPE", 256)]
#[case::wide_string_type("TYPE T : WSTRING(10); END_TYPE", 22)]
#[case::string_length_constant("TYPE T : STRING(N); END_TYPE", 10)]
#[case::array_type("TYPE T : ARRAY[1..10] OF INT; END_TYPE", 20)]
#[case::array_bound_constant("TYPE T : ARRAY[0..N] OF BYTE; END_TYPE", 10)]
#[case::array_bound_expression("TYPE T : ARRAY[0..2 * N - 1] OF BYTE; END_TYPE", 18)]
#[case::array_bound_negative("TYPE T : ARRAY[-3..3] OF BYTE; END_TYPE", 7)]
#[case::two_dimensional_array("TYPE T : ARRAY[1..2, 1..3] OF DWORD; END_TYPE", 24)]
#[case::enumeration_without_base("TYPE T : (A, B); END_TYPE", 2)]
#[case::enumeration_with_base("TYPE T : (A, B) DWORD; END_TYPE", 4)]
#[case::subrange("TYPE T : UINT(1..10); END_TYPE", 2)]
#[case::alias_of_structure(
    "TYPE S : STRUCT a : LINT; END_STRUCT; END_TYPE
TYPE T : S; END_TYPE",
    8
)]
#[case::structure_of_strings(
    "TYPE T : STRUCT mask : DWORD; fmt : STRING(255); arg : STRING(255); END_STRUCT; END_TYPE",
    516
)]
#[case::structure_with_aligned_members(
    "TYPE T : STRUCT a : LINT; b : DINT; c : INT; d : BYTE; e : BOOL; END_STRUCT; END_TYPE",
    16
)]
#[case::structure_with_named_string_member(
    "TYPE S : STRING(3); END_TYPE
TYPE T : STRUCT a : DWORD; s : S; END_STRUCT; END_TYPE",
    8
)]
#[case::nested_structure(
    "TYPE P : STRUCT x : REAL; y : REAL; END_STRUCT; END_TYPE
TYPE T : STRUCT a : P; b : P; c : DINT; d : DINT; END_STRUCT; END_TYPE",
    24
)]
#[case::structure_with_array_member(
    "TYPE T : STRUCT a : ARRAY[1..3] OF INT; b : INT; END_STRUCT; END_TYPE",
    8
)]
#[case::members_with_initial_values(
    "TYPE T : STRUCT a : DINT := 5; e : (X, Y); f : INT := 1; s : STRING[3] := 'ab'; END_STRUCT; END_TYPE",
    12
)]
#[case::structure_member_with_initial_value(
    "TYPE P : STRUCT x : DINT; END_STRUCT; END_TYPE
TYPE T : STRUCT p : P := (x := 1); END_STRUCT; END_TYPE",
    4
)]
#[case::structure_initialization_type(
    "TYPE P : STRUCT x : DINT; END_STRUCT; END_TYPE
TYPE T : P := (x := 1); END_TYPE",
    4
)]
#[case::array_of_strings("TYPE T : ARRAY[1..2] OF STRING[3]; END_TYPE", 8)]
#[case::member_of_named_array_type(
    "TYPE A : ARRAY[1..2] OF INT; END_TYPE
TYPE T : STRUCT a : A; END_STRUCT; END_TYPE",
    4
)]
fn size_of_when_layout_needs_no_padding_then_twincat_size(
    #[case] types: &str,
    #[case] expected: i128,
) {
    assert_eq!(size_of_t(types), Ok(expected));
}

#[rstest]
#[case::padding_at_end("TYPE T : STRUCT a : DINT; b : BYTE; END_STRUCT; END_TYPE")]
#[case::padding_before_member("TYPE T : STRUCT a : BYTE; b : DINT; END_STRUCT; END_TYPE")]
#[case::padding_inside_nested_alignment(
    "TYPE P : STRUCT x : LINT; END_STRUCT; END_TYPE
TYPE T : STRUCT a : DINT; p : P; END_STRUCT; END_TYPE"
)]
#[case::bit_member("TYPE T : STRUCT a : BIT; b : BIT; END_STRUCT; END_TYPE")]
#[case::union("TYPE T : UNION a : DINT; b : REAL; END_UNION; END_TYPE")]
#[case::function_block_member(
    "FUNCTION_BLOCK FB END_FUNCTION_BLOCK
TYPE T : STRUCT f : FB; END_STRUCT; END_TYPE"
)]
#[case::pointer_type("TYPE T : POINTER TO INT; END_TYPE")]
#[case::unknown_bound_constant("TYPE T : ARRAY[0..M] OF BYTE; END_TYPE")]
#[case::unknown_length_constant("TYPE T : STRING(M); END_TYPE")]
#[case::bound_that_uses_sizeof("TYPE T : ARRAY[1..SIZEOF(LREAL)] OF INT; END_TYPE")]
#[case::reversed_array_bounds("TYPE T : ARRAY[3..1] OF INT; END_TYPE")]
#[case::string_too_large("TYPE T : STRING(340282366920938463463374607431768211455); END_TYPE")]
#[case::array_too_large(
    "TYPE T : ARRAY[0..170141183460469231731687303715884105726, 1..9] OF LINT; END_TYPE"
)]
#[case::types_that_name_each_other("TYPE T : U; END_TYPE TYPE U : T; END_TYPE")]
fn size_of_when_twincat_size_not_computed_then_unsupported(#[case] types: &str) {
    assert!(size_of_t(types).is_err());
}

/// The twincat profile selects 80 characters, and the option replaces it.
#[rstest]
#[case::alias("TYPE T : STRING; END_TYPE", 81, 11)]
#[case::wide_alias("TYPE T : WSTRING; END_TYPE", 162, 22)]
#[case::member("TYPE T : STRUCT s : STRING; END_STRUCT; END_TYPE", 81, 11)]
#[case::array_element("TYPE T : ARRAY[1..2] OF STRING; END_TYPE", 162, 22)]
fn size_of_when_string_without_length_then_policy_selects_length(
    #[case] types: &str,
    #[case] with_80: i128,
    #[case] with_10: i128,
) {
    let of_10 = CompilerOptions {
        policy_default_string_length: 10,
        ..twincat()
    };

    assert_eq!(size_of_t(types), Ok(with_80));
    assert_eq!(size_of_t_with(types, &of_10), Ok(with_10));
}

/// The reason names the part of the type that has no size, not only the type
/// asked for.
#[test]
fn size_of_when_nested_member_needs_padding_then_reason_names_it() {
    let reason = size_of_t(
        "TYPE Inner : STRUCT a : BYTE; b : DINT; END_STRUCT; END_TYPE
         TYPE T : ARRAY[1..2] OF Inner; END_TYPE",
    );

    assert_eq!(
        reason,
        Err("the structure 'Inner', whose member 'b' needs padding before it".into())
    );
}

#[rstest]
#[case::declared("T", true)]
#[case::other_case("t", true)]
#[case::undeclared("U", false)]
#[case::constant("N", false)]
fn declares_when_name_then_whether_type_declares_it(#[case] name: &str, #[case] expected: bool) {
    let source = "VAR_GLOBAL CONSTANT N : INT := 9; END_VAR TYPE T : INT; END_TYPE";
    let options = CompilerOptions {
        allow_top_level_var_global: true,
        ..twincat()
    };
    let lib = parse_program(source, &FileId::default(), &options).unwrap();

    let sizes = DeclaredSizes::of(&lib, &options);

    assert_eq!(sizes.declares(&Id::from(name)), expected);
}
